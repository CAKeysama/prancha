-- Testes do histórico de leitura na conta: permissões, isolamento, a mesma leitura uma vez só, troca de fonte, apagar,
-- páginas do pull e exclusão da conta. Roda com supabase/tests/run.sh, depois das migrações.
\set ON_ERROR_STOP on
\set QUIET on
\o /dev/null

insert into auth.users (id, email) values
  ('00000000-0000-0000-0000-0000000000d1', 'caio@example.com'),
  ('00000000-0000-0000-0000-0000000000d2', 'duda@example.com');

create function pg_temp.obra(key text, extra jsonb default '{}') returns jsonb language sql as $$
  select jsonb_build_object('t', 'work', 'key', key, 'kind', 'series', 'address', '["série","demo","demo","' || key || '"]',
                            'title', 'Farol de Papel', 'genres', '["Drama"]'::jsonb, 'at', 1763200000000) || extra $$;
create function pg_temp.leitura(uid text, work text, extra jsonb default '{}') returns jsonb language sql as $$
  select jsonb_build_object('t', 'reading', 'uid', uid, 'work', work, 'item', 'cap-1', 'title', 'Capítulo 1', 'number', '1',
                            'started_at', 1763200000000, 'ended_at', 1763200600000, 'active_ms', 500000, 'pages', 9, 'page_count', 20,
                            'finished', false, 'mode', 'webtoon', 'platform', 'windows', 'utc_offset', -180) || extra $$;
create function pg_temp.enviar(variadic c jsonb[]) returns jsonb language sql as $$ select public.sync_history_push(to_jsonb(c)) $$;
create function pg_temp.a() returns text language sql as $$ select repeat('a', 32) $$;
create function pg_temp.b() returns text language sql as $$ select repeat('b', 32) $$;
create function pg_temp.conferir(ok boolean, o_que text) returns void language plpgsql as $$
begin if ok is not true then raise exception '%', o_que; end if; end $$;
grant execute on all functions in schema pg_temp to anon, authenticated;

\echo '1. anon não chama nada, authenticated não lê as tabelas e sem login não sincroniza'
set role anon;
do $$ begin
  perform public.sync_history_pull(0, 10);
  raise exception 'anon chamou';
exception when insufficient_privilege then null; end $$;
do $$ begin
  perform public.sync_history_push('[]');
  raise exception 'anon chamou';
exception when insufficient_privilege then null; end $$;
reset role;
set role authenticated;
set request.jwt.claim.sub = '';
do $$ begin
  perform public.sync_history_pull(0, 10);
  raise exception 'passou sem login';
exception when insufficient_privilege then null; end $$;
set request.jwt.claim.sub = '00000000-0000-0000-0000-0000000000d1';
do $$ begin
  perform 1 from sync.history_readings;
  raise exception 'leu direto';
exception when insufficient_privilege then null; end $$;

\echo '2. a mesma leitura enviada de novo só cresce e continua uma'
do $$ declare p jsonb; r jsonb; antes bigint; begin
  perform pg_temp.enviar(pg_temp.obra(pg_temp.a()), pg_temp.leitura('u1', pg_temp.a()));
  perform pg_temp.enviar(pg_temp.leitura('u1', pg_temp.a(), '{"active_ms":700000,"pages":20,"ended_at":1763200900000,"finished":true}'));
  perform pg_temp.enviar(pg_temp.leitura('u1', pg_temp.a()));
  p := public.sync_history_pull(0, 100);
  perform pg_temp.conferir(jsonb_array_length(p -> 'changes') = 2, 'devia haver uma obra e uma leitura: ' || p::text);
  r := p -> 'changes' -> 1;
  perform pg_temp.conferir(r ->> 'active_ms' = '700000' and r ->> 'pages' = '20' and (r ->> 'finished')::boolean and r ->> 'ended_at' = '1763200900000', 'voltou atrás: ' || r::text);
  antes := (p ->> 'next')::bigint;
  perform pg_temp.enviar(pg_temp.obra(pg_temp.a(), '{"at":1763300000000}'), pg_temp.leitura('u1', pg_temp.a()));
  perform pg_temp.conferir(jsonb_array_length(public.sync_history_pull(antes, 100) -> 'changes') = 0, 'o que não mudou voltou no pull');
end $$;

\echo '3. a ficha mais nova vence, sem apagar o que ela não sabe'
do $$ declare w jsonb; begin
  perform pg_temp.enviar(pg_temp.obra(pg_temp.a(), '{"at":1763400000000,"title":"Farol","author":"Ana","genres":[],"cover_url":"https://x.test/c.jpg"}'));
  perform pg_temp.enviar(pg_temp.obra(pg_temp.a(), '{"at":1763100000000,"title":"Velho"}'));
  select item into w from jsonb_array_elements(public.sync_history_pull(0, 100) -> 'changes') item where item ->> 't' = 'work';
  perform pg_temp.conferir(w ->> 'title' = 'Farol' and w ->> 'author' = 'Ana' and w -> 'genres' = '["Drama"]' and w ->> 'cover_url' like 'https%', 'ficha: ' || w::text);
end $$;

\echo '4. trocar de fonte leva a leitura, e um envio antigo não a devolve'
do $$ declare r jsonb; begin
  perform pg_temp.enviar(pg_temp.obra(pg_temp.b()), pg_temp.leitura('u1', pg_temp.b(), '{"item":"x-1","moved_at":1763500000000}'));
  perform pg_temp.enviar(pg_temp.leitura('u1', pg_temp.a()));
  select item into r from jsonb_array_elements(public.sync_history_pull(0, 100) -> 'changes') item where item ->> 't' = 'reading';
  perform pg_temp.conferir(r ->> 'work' = pg_temp.b() and r ->> 'item' = 'x-1', 'troca: ' || r::text);
end $$;

\echo '5. outra conta não vê nada'
set request.jwt.claim.sub = '00000000-0000-0000-0000-0000000000d2';
do $$ begin
  perform pg_temp.conferir(jsonb_array_length(public.sync_history_pull(0, 100) -> 'changes') = 0, 'viu a conta alheia');
  perform pg_temp.enviar(pg_temp.obra(pg_temp.a()), pg_temp.leitura('u1', pg_temp.a(), '{"pages":1}'));
end $$;
set request.jwt.claim.sub = '00000000-0000-0000-0000-0000000000d1';

\echo '6. páginas do pull, em ordem e sem repetir'
do $$ declare p jsonb; desde bigint := 0; total integer := 0; begin
  for i in 2..8 loop perform pg_temp.enviar(pg_temp.leitura('u' || i, pg_temp.a(), jsonb_build_object('started_at', 1763200000000 + i * 1000))); end loop;
  loop
    p := public.sync_history_pull(desde, 3);
    total := total + jsonb_array_length(p -> 'changes');
    desde := (p ->> 'next')::bigint;
    exit when not (p ->> 'more')::boolean;
  end loop;
  perform pg_temp.conferir(total = 10, 'duas obras e oito leituras, vieram ' || total);
end $$;

\echo '7. apagar uma obra, e depois tudo: o que foi lido antes não volta, o que vier depois entra'
do $$ declare p jsonb; r jsonb; begin
  perform pg_temp.enviar(jsonb_build_object('t', 'gone', 'work', pg_temp.a(), 'at', 1763200005000));
  r := pg_temp.enviar(pg_temp.obra(pg_temp.a()), pg_temp.leitura('u3', pg_temp.a(), '{"started_at":1763200003000}'));
  perform pg_temp.conferir(r ->> 'skipped' = '1', 'a leitura apagada entrou: ' || r::text);
  p := public.sync_history_pull(0, 100);
  perform pg_temp.conferir((select count(*) from jsonb_array_elements(p -> 'changes') i where i ->> 't' = 'reading') = 4, 'sobraram: ' || p::text);
  perform pg_temp.enviar(jsonb_build_object('t', 'gone', 'work', repeat('0', 32), 'at', 1763600000000));
  p := public.sync_history_pull(0, 100);
  perform pg_temp.conferir((select count(*) from jsonb_array_elements(p -> 'changes') i where i ->> 't' <> 'gone') = 0, 'sobrou histórico: ' || p::text);
  r := pg_temp.enviar(pg_temp.obra(pg_temp.b()), pg_temp.leitura('novo', pg_temp.b(), '{"started_at":1763600001000,"ended_at":1763600002000}'));
  perform pg_temp.conferir(r ->> 'skipped' = '0', 'a leitura nova não entrou');
end $$;

\echo '8. dados inválidos recusam o envio todo'
do $$ declare ruim jsonb; begin
  foreach ruim in array array[pg_temp.leitura('x', 'curta'), pg_temp.leitura('x', pg_temp.a(), '{"started_at":5}'), pg_temp.leitura('x', pg_temp.a(), '{"started_at":1763700000000,"ended_at":1763700001000,"pages":"1"}'),
                              pg_temp.leitura(repeat('x', 65), pg_temp.a(), '{"started_at":1763700000000,"ended_at":1763700001000}'), pg_temp.obra(pg_temp.a(), '{"kind":"outro"}'), '{"t":"outra"}'::jsonb, '3'::jsonb] loop
    begin
      perform pg_temp.enviar(ruim);
      raise exception using message = 'aceitou ' || ruim::text, errcode = 'P0001';
    exception when invalid_parameter_value then null; end;
  end loop;
end $$;

\echo '9. apagar a conta leva o histórico dela, e só o dela'
do $$ begin perform public.sync_forget_me(); end $$;
reset role;
do $$ begin
  if exists (select 1 from sync.history_readings where user_id = '00000000-0000-0000-0000-0000000000d1')
     or exists (select 1 from sync.history_works where user_id = '00000000-0000-0000-0000-0000000000d1')
     or exists (select 1 from sync.history_gone where user_id = '00000000-0000-0000-0000-0000000000d1') then
    raise exception 'sobrou histórico da conta apagada';
  end if;
  if not exists (select 1 from sync.history_readings where user_id = '00000000-0000-0000-0000-0000000000d2' and pages = 1) then
    raise exception 'apagou o histórico da conta errada';
  end if;
end $$;

\echo 'Histórico de leitura: tudo certo.'
