-- Histórico de leitura entre aparelhos: uma conta, um Recap. Ver docs/SINCRONIZACAO.md.
--
-- Só acrescenta: tabelas e funções novas no schema `sync`, sem mudar nenhuma que já existia. Um app antigo não chama nada
-- daqui, e um app novo sem esta migração continua com o Recap só do aparelho.
--
-- Sobem a ficha da obra (título, autor, gêneros, capa da fonte) e cada leitura (capítulo, começo, fim, tempo, páginas,
-- modo, sistema e fuso), inclusive das HQs da pessoa, que entram pelo título. Nenhum arquivo, página ou imagem.
--
--   sync_history_push(mudanças)      grava leituras e fichas, e apaga o que a pessoa apagou.
--   sync_history_pull(desde, limite) devolve o que mudou depois do cursor, em ordem.
--
-- Cada leitura tem um `uid` dado pelo aparelho onde ela aconteceu: subir de novo atualiza a mesma linha, e nada conta duas
-- vezes. `seq`, a trava por conta, o limite de chamadas e as datas são os da sincronização (20261115220000_sync.sql).
-- sync_forget_me apaga também isto, pela chave estrangeira com auth.users.

-- work_key = 16 bytes do BLAKE3 do endereço da obra, em hexadecimal. O endereço é o JSON do histórico do app:
-- ["série",extensão,fonte,obra], ["coleção",nome] ou ["arquivo",fingerprint].
create table sync.history_works (
  user_id uuid not null references auth.users (id) on delete cascade,
  work_key text not null check (work_key ~ '^[0-9a-f]{32}$'),
  kind text not null check (kind in ('series', 'comic')),
  address text not null check (length(address) between 1 and 2400),
  title text not null check (length(title) between 1 and 512),
  author text check (length(author) <= 512),
  genres jsonb not null default '[]' check (jsonb_typeof(genres) = 'array' and octet_length(genres::text) <= 4096),
  cover_url text check (length(cover_url) <= 2048),
  changed_at bigint not null,
  seq bigint not null,
  updated_at timestamptz not null default now(),
  primary key (user_id, work_key)
);

create table sync.history_readings (
  user_id uuid not null references auth.users (id) on delete cascade,
  uid text not null check (length(uid) between 1 and 64),
  work_key text not null check (work_key ~ '^[0-9a-f]{32}$'),
  item_key text not null check (length(item_key) between 1 and 1024),
  item_title text not null check (length(item_title) <= 300),
  item_number text check (length(item_number) <= 32),
  started_at bigint not null,
  ended_at bigint not null check (ended_at >= started_at),
  -- Nulos nas leituras de antes de o tempo ser medido.
  active_ms bigint check (active_ms >= 0),
  pages integer check (pages >= 0),
  page_count integer check (page_count >= 0),
  finished boolean not null default false,
  mode text check (length(mode) <= 16),
  platform text check (length(platform) <= 16),
  utc_offset integer check (utc_offset between -840 and 840),
  -- Quando a leitura passou para outra obra (a pessoa trocou de fonte). 0: nunca.
  moved_at bigint not null default 0,
  seq bigint not null,
  updated_at timestamptz not null default now(),
  primary key (user_id, uid)
);

-- O que a pessoa apagou: as leituras da obra que começaram até gone_at. A chave de zeros é o histórico todo.
-- Fica para sempre: um aparelho que volta depois de meses não traz de volta o que foi apagado.
create table sync.history_gone (
  user_id uuid not null references auth.users (id) on delete cascade,
  work_key text not null check (work_key ~ '^[0-9a-f]{32}$'),
  gone_at bigint not null,
  seq bigint not null,
  updated_at timestamptz not null default now(),
  primary key (user_id, work_key)
);

create index history_works_seq on sync.history_works (user_id, seq);
create index history_readings_seq on sync.history_readings (user_id, seq);
create index history_gone_seq on sync.history_gone (user_id, seq);
create index history_readings_work on sync.history_readings (user_id, work_key);

do $$
declare
  t text;
begin
  foreach t in array array['history_works', 'history_readings', 'history_gone'] loop
    execute format('alter table sync.%I enable row level security', t);
    execute format('create policy own_rows on sync.%I for all to authenticated using (user_id = auth.uid()) with check (user_id = auth.uid())', t);
    execute format('create trigger stamp before insert or update on sync.%I for each row execute function sync.stamp()', t);
    execute format('revoke all on sync.%I from public, anon, authenticated', t);
  end loop;
end;
$$;

-- Até quando as leituras desta obra foram apagadas. 0: nunca.
create function sync.history_gone_at(p_user uuid, p_work text) returns bigint
language sql stable
set search_path = ''
as $$
  select coalesce(max(gone_at), 0) from sync.history_gone
   where user_id = p_user and work_key in (p_work, '00000000000000000000000000000000')
$$;

create function sync.int(value jsonb) returns bigint
language plpgsql immutable
set search_path = ''
as $$
begin
  if value is null or jsonb_typeof(value) = 'null' then
    return null;
  end if;
  if jsonb_typeof(value) <> 'number' then
    raise exception 'número inválido' using errcode = '22023';
  end if;
  return (value #>> '{}')::numeric::bigint;
end;
$$;

-- p_changes, em ordem:
--   {"t":"work", "key", "kind", "address", "title", "author", "genres", "cover_url", "at"}
--   {"t":"reading", "uid", "work", "item", "title", "number", "started_at", "ended_at", "active_ms", "pages", "page_count",
--    "finished", "mode", "platform", "utc_offset", "moved_at"}
--   {"t":"gone", "work", "at"}
-- Uma leitura já apagada é pulada e contada em "skipped"; uma mudança inválida recusa o envio todo.
create function public.sync_history_push(p_changes jsonb) returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_user uuid := sync.enter();
  lim jsonb := sync.limits();
  c jsonb;
  t text;
  v_work text;
  v_at bigint;
  v_started bigint;
  applied integer := 0;
  skipped integer := 0;
begin
  perform pg_advisory_xact_lock(hashtextextended('sync:' || v_user::text, 0));
  if p_changes is null or jsonb_typeof(p_changes) <> 'array' then
    raise exception 'mudanças inválidas' using errcode = '22023';
  end if;
  if jsonb_array_length(p_changes) > (lim ->> 'max_changes')::integer
     or octet_length(p_changes::text) > (lim ->> 'max_bytes')::integer then
    raise exception 'envio grande demais' using errcode = '54000';
  end if;

  for c in select value from jsonb_array_elements(p_changes) loop
    if jsonb_typeof(c) <> 'object' then
      raise exception 'mudança inválida' using errcode = '22023';
    end if;
    t := c ->> 't';

    if t = 'work' then
      v_at := sync.ts(c -> 'at');
      if v_at is null or coalesce(c ->> 'kind', '') not in ('series', 'comic') then
        raise exception 'obra inválida' using errcode = '22023';
      end if;
      -- A ficha mais nova vence, mas o que ela não sabe não apaga o que já se sabia. Igual à guardada, não conta como mudança.
      insert into sync.history_works as w (user_id, work_key, kind, address, title, author, genres, cover_url, changed_at, seq)
      values (v_user, sync.key(c -> 'key'), c ->> 'kind', sync.text(c -> 'address', 2400), sync.text(c -> 'title', 512),
              sync.text(c -> 'author', 512, false), coalesce(nullif(c -> 'genres', 'null'::jsonb), '[]'::jsonb),
              sync.text(c -> 'cover_url', 2048, false), v_at, 0)
      on conflict (user_id, work_key) do update
        set title = excluded.title, author = coalesce(excluded.author, w.author),
            genres = case when excluded.genres = '[]'::jsonb then w.genres else excluded.genres end,
            cover_url = coalesce(excluded.cover_url, w.cover_url), changed_at = excluded.changed_at
        where excluded.changed_at > w.changed_at
          and (excluded.title, coalesce(excluded.author, w.author),
               case when excluded.genres = '[]'::jsonb then w.genres else excluded.genres end, coalesce(excluded.cover_url, w.cover_url))
              is distinct from (w.title, w.author, w.genres, w.cover_url);

    elsif t = 'reading' then
      v_work := sync.key(c -> 'work');
      v_started := sync.ts(c -> 'started_at');
      if v_started is null or sync.ts(c -> 'ended_at') is null then
        raise exception 'leitura sem data' using errcode = '22023';
      end if;
      if v_started <= sync.history_gone_at(v_user, v_work) then
        skipped := skipped + 1;
        continue;
      end if;
      -- A mesma leitura só cresce, como no app. A obra dela muda quando a pessoa troca de fonte: vale a troca mais nova.
      insert into sync.history_readings as r (user_id, uid, work_key, item_key, item_title, item_number, started_at, ended_at,
                                              active_ms, pages, page_count, finished, mode, platform, utc_offset, moved_at, seq)
      values (v_user, sync.text(c -> 'uid', 64), v_work, sync.text(c -> 'item', 1024), coalesce(sync.text(c -> 'title', 300, false), ''),
              sync.text(c -> 'number', 32, false), v_started, greatest(sync.ts(c -> 'ended_at'), v_started),
              sync.int(c -> 'active_ms'), sync.int(c -> 'pages')::integer, sync.int(c -> 'page_count')::integer,
              coalesce(sync.bool(c -> 'finished'), false), sync.text(c -> 'mode', 16, false), sync.text(c -> 'platform', 16, false),
              sync.int(c -> 'utc_offset')::integer, least(greatest(coalesce(sync.int(c -> 'moved_at'), 0), 0), sync.now_ms()), 0)
      on conflict (user_id, uid) do update
        set ended_at = greatest(r.ended_at, excluded.ended_at), active_ms = greatest(r.active_ms, excluded.active_ms),
            pages = greatest(r.pages, excluded.pages), page_count = coalesce(excluded.page_count, r.page_count),
            finished = r.finished or excluded.finished, mode = coalesce(excluded.mode, r.mode),
            work_key = case when excluded.moved_at > r.moved_at then excluded.work_key else r.work_key end,
            item_key = case when excluded.moved_at > r.moved_at then excluded.item_key else r.item_key end,
            item_title = case when excluded.moved_at > r.moved_at then excluded.item_title else r.item_title end,
            item_number = case when excluded.moved_at > r.moved_at then excluded.item_number else r.item_number end,
            moved_at = greatest(r.moved_at, excluded.moved_at);

    elsif t = 'gone' then
      v_work := sync.key(c -> 'work');
      v_at := sync.ts(c -> 'at');
      if v_at is null then
        raise exception 'data ausente' using errcode = '22023';
      end if;
      insert into sync.history_gone as g (user_id, work_key, gone_at, seq) values (v_user, v_work, v_at, 0)
      on conflict (user_id, work_key) do update set gone_at = greatest(g.gone_at, excluded.gone_at);
      delete from sync.history_readings
       where user_id = v_user and started_at <= v_at and (work_key = v_work or v_work = '00000000000000000000000000000000');

    else
      raise exception 'tipo de mudança desconhecido' using errcode = '22023';
    end if;
    applied := applied + 1;
  end loop;

  -- A ficha só existe enquanto há leitura: o título de uma obra apagada também sai.
  if skipped > 0 or p_changes @> '[{"t":"gone"}]'::jsonb then
    delete from sync.history_works w
     where w.user_id = v_user and not exists (select 1 from sync.history_readings r where r.user_id = v_user and r.work_key = w.work_key);
  end if;
  if (select count(*) from sync.history_readings where user_id = v_user) > 100000
     or (select count(*) from sync.history_works where user_id = v_user) > 10000
     or (select count(*) from sync.history_gone where user_id = v_user) > 10000 then
    raise exception 'a conta passou do limite do histórico de leitura' using errcode = '54000';
  end if;
  return jsonb_build_object('applied', applied, 'skipped', skipped);
end;
$$;

create function sync.history_changes(p_user uuid, p_since bigint, p_limit integer) returns table (seq bigint, item jsonb)
language sql stable
set search_path = ''
as $$
  select * from (
    (select w.seq, jsonb_build_object('t', 'work', 'key', w.work_key, 'kind', w.kind, 'address', w.address, 'title', w.title,
                                      'author', w.author, 'genres', w.genres, 'cover_url', w.cover_url, 'at', w.changed_at)
       from sync.history_works w where w.user_id = p_user and w.seq > p_since order by w.seq limit p_limit)
    union all
    (select r.seq, jsonb_build_object('t', 'reading', 'uid', r.uid, 'work', r.work_key, 'item', r.item_key, 'title', r.item_title,
                                      'number', r.item_number, 'started_at', r.started_at, 'ended_at', r.ended_at,
                                      'active_ms', r.active_ms, 'pages', r.pages, 'page_count', r.page_count, 'finished', r.finished,
                                      'mode', r.mode, 'platform', r.platform, 'utc_offset', r.utc_offset, 'moved_at', r.moved_at)
       from sync.history_readings r where r.user_id = p_user and r.seq > p_since order by r.seq limit p_limit)
    union all
    (select g.seq, jsonb_build_object('t', 'gone', 'work', g.work_key, 'at', g.gone_at)
       from sync.history_gone g where g.user_id = p_user and g.seq > p_since order by g.seq limit p_limit)
  ) x
  order by x.seq
  limit p_limit
$$;

create function public.sync_history_pull(p_since bigint default 0, p_limit integer default 1000) returns jsonb
language plpgsql
security definer
set search_path = ''
as $$
declare
  v_user uuid := sync.enter();
  v_limit integer := least(greatest(coalesce(p_limit, 1000), 1), (sync.limits() ->> 'pull_limit')::integer);
  v_since bigint := greatest(coalesce(p_since, 0), 0);
  v_items jsonb;
  v_last bigint;
  v_count integer;
begin
  select coalesce(jsonb_agg(c.item order by c.seq), '[]'::jsonb), max(c.seq), count(*)
    into v_items, v_last, v_count
    from sync.history_changes(v_user, v_since, v_limit) c;
  return jsonb_build_object(
    'changes', v_items,
    'next', coalesce(v_last, v_since),
    'more', v_count = v_limit and exists (select 1 from sync.history_changes(v_user, v_last, 1)));
end;
$$;

revoke all on function sync.history_gone_at(uuid, text) from public, anon, authenticated;
revoke all on function sync.history_changes(uuid, bigint, integer) from public, anon, authenticated;
revoke all on function sync.int(jsonb) from public, anon, authenticated;
revoke all on function public.sync_history_push(jsonb) from public, anon;
revoke all on function public.sync_history_pull(bigint, integer) from public, anon;
grant execute on function public.sync_history_push(jsonb) to authenticated;
grant execute on function public.sync_history_pull(bigint, integer) to authenticated;
