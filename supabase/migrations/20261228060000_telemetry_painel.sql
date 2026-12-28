-- O painel (site/admin) passa a comparar versões e a perceber quando os dados param de chegar. A função é a mesma de
-- 20261109140000_telemetry.sql com campos a mais; nenhum campo antigo mudou, então o painel anterior continua
-- funcionando. `create or replace` mantém as permissões (só quem está em telemetry.admins recebe algo).
-- Continua devolvendo só totais: nenhuma linha leva install_id.

create or replace function public.telemetry_report(p_from date, p_to date, p_version text default null, p_category text default null)
returns jsonb
language plpgsql
stable
security definer
set search_path = ''
as $$
declare
  result jsonb;
  -- O período de mesmo tamanho logo antes, para o painel dizer se o número subiu ou desceu.
  v_span integer := p_to - p_from + 1;
begin
  if not public.telemetry_is_admin() then
    raise exception 'telemetry: forbidden' using errcode = '42501';
  end if;
  if p_from is null or p_to is null or p_to < p_from or p_to - p_from > 366 then
    raise exception 'telemetry: period' using errcode = '22023';
  end if;

  with
  days as (
    select * from telemetry.install_days
    where day between p_from and p_to and (p_version is null or app_version = p_version)
  ),
  -- A versão de cada instalação é a do último dia em que ela apareceu no período.
  latest as (
    select distinct on (install_id) install_id, app_version, platform, channel
    from days order by install_id, day desc
  ),
  errs as (
    select * from telemetry.errors
    where day between p_from and p_to
      and (p_version is null or app_version = p_version)
      and (p_category is null or category = p_category)
  ),
  src as (
    select * from telemetry.source_usage s
    where s.day between p_from and p_to
      and (p_version is null or exists (
        select 1 from days d where d.install_id = s.install_id and d.day = s.day))
  ),
  perf as (
    select * from telemetry.performance
    where day between p_from and p_to and (p_version is null or app_version = p_version)
  ),
  -- As versões lado a lado: sem o filtro de versão, para comparar mesmo com uma escolhida. install_days guarda só a
  -- última versão de cada dia; as aberturas por versão vêm das medições de abertura, que são exatas quando a pessoa
  -- atualiza no meio do dia.
  all_days as (
    select * from telemetry.install_days where day between p_from and p_to
  ),
  all_latest as (
    select distinct on (install_id) install_id, app_version from all_days order by install_id, day desc
  ),
  all_errs as (
    select * from telemetry.errors where day between p_from and p_to
  ),
  all_perf as (
    select * from telemetry.performance where day between p_from and p_to
  ),
  prev_days as (
    select * from telemetry.install_days
    where day between p_from - v_span and p_from - 1 and (p_version is null or app_version = p_version)
  ),
  totals as (
    select
      (select count(distinct install_id) from days) as installs,
      (select coalesce(sum(launches), 0) from days) as launches,
      (select coalesce(sum(unclean_exits), 0) from days) as unclean_exits,
      (select coalesce(sum(count), 0) from errs) as errors,
      (select count(distinct install_id) from errs) as installs_with_errors,
      (select coalesce(sum(event_count), 0) from telemetry.batches
         where received_at >= p_from and received_at < p_to + 1) as events,
      (select count(*) from telemetry.batches where received_at >= p_from and received_at < p_to + 1) as batches
  )
  select jsonb_build_object(
    'period', jsonb_build_object('from', p_from, 'to', p_to),
    'totals', (select to_jsonb(totals) from totals),
    'versions', coalesce((
      select jsonb_agg(v order by v.installs desc, v.version desc) from (
        select app_version as version, count(*) as installs from latest group by app_version
      ) v), '[]'::jsonb),
    'allVersions', coalesce((
      select jsonb_agg(distinct app_version) from telemetry.install_days where day between p_from and p_to), '[]'::jsonb),
    'platforms', coalesce((
      select jsonb_agg(p order by p.installs desc) from (
        select platform, count(*) as installs from latest group by platform
      ) p), '[]'::jsonb),
    'channels', coalesce((
      select jsonb_agg(c order by c.installs desc) from (
        select channel, count(*) as installs from latest group by channel
      ) c), '[]'::jsonb),
    'adoption', coalesce((
      select jsonb_agg(a order by a.day, a.version) from (
        select day, app_version as version, count(distinct install_id) as installs from days group by day, app_version
      ) a), '[]'::jsonb),
    'daily', coalesce((
      select jsonb_agg(d order by d.day) from (
        select g.day::date as day,
               (select count(distinct install_id) from days where days.day = g.day) as installs,
               (select coalesce(sum(launches), 0) from days where days.day = g.day) as launches,
               (select coalesce(sum(unclean_exits), 0) from days where days.day = g.day) as unclean_exits,
               (select coalesce(sum(count), 0) from errs where errs.day = g.day) as errors
        from generate_series(p_from, p_to, interval '1 day') g(day)
      ) d), '[]'::jsonb),
    'sources', coalesce((
      select jsonb_agg(s order by s.queries + s.opens desc, s.source) from (
        select source, sum(queries) as queries, sum(opens) as opens, sum(chapters) as chapters, sum(errors) as errors,
               count(distinct install_id) as installs, count(distinct day) as active_days, max(day) as last_day
        from src group by source order by sum(queries) + sum(opens) desc limit 50
      ) s), '[]'::jsonb),
    'errorsByVersion', coalesce((
      select jsonb_agg(e order by e.errors desc) from (
        select app_version as version, sum(count) as errors from errs group by app_version
      ) e), '[]'::jsonb),
    'errorsByPlatform', coalesce((
      select jsonb_agg(e order by e.errors desc) from (
        select platform, sum(count) as errors from errs group by platform
      ) e), '[]'::jsonb),
    'errorsByComponent', coalesce((
      select jsonb_agg(e order by e.errors desc) from (
        select component, sum(count) as errors from errs group by component order by 2 desc limit 15
      ) e), '[]'::jsonb),
    'errorsByCategory', coalesce((
      select jsonb_agg(e order by e.errors desc) from (
        select category, sum(count) as errors from errs group by category
      ) e), '[]'::jsonb),
    'topErrors', coalesce((
      select jsonb_agg(e order by e.errors desc) from (
        select category, component, code, http_status, sum(count) as errors, count(distinct install_id) as installs,
               (array_agg(app_version order by string_to_array(app_version, '.')::int[]))[1] as first_version,
               (array_agg(app_version order by string_to_array(app_version, '.')::int[] desc))[1] as last_version,
               min(day) as first_day, max(day) as last_day,
               (select jsonb_agg(distinct p) from unnest(array_agg(platform)) p) as platforms,
               (select jsonb_object_agg(x.day, x.n) from (
                  select e.day, sum(e.count) as n from errs e
                  where e.category = errs.category and e.component = errs.component and e.code = errs.code and e.http_status = errs.http_status
                  group by e.day) x) as by_day
        from errs group by category, component, code, http_status order by sum(count) desc limit 20
      ) e), '[]'::jsonb),
    'performance', coalesce((
      select jsonb_agg(p order by p.metric) from (
        select metric, sum(count) as samples, round(sum(total_ms)::numeric / nullif(sum(count), 0)) as avg_ms, max(max_ms) as max_ms
        from perf group by metric
      ) p), '[]'::jsonb),
    -- Desde quando há dados, quando chegou o último lote e quando cada plataforma apareceu, sem filtro nenhum:
    -- é assim que o painel percebe que os números pararam de chegar.
    'since', (select min(day) from telemetry.install_days),
    'lastReceived', (select max(received_at) from telemetry.batches),
    'platformsSeen', coalesce((
      select jsonb_agg(p order by p.platform) from (
        select platform, count(distinct install_id) as installs, min(day) as first_day, max(day) as last_day
        from telemetry.install_days group by platform
      ) p), '[]'::jsonb),
    'previous', (
      select jsonb_build_object('from', p_from - v_span, 'to', p_from - 1, 'installs', count(distinct install_id),
        'launches', coalesce(sum(launches), 0), 'unclean_exits', coalesce(sum(unclean_exits), 0))
      from prev_days),
    'versionStats', coalesce((
      select jsonb_agg(v order by string_to_array(v.version, '.')::int[] desc) from (
        select n.version,
               (select count(distinct install_id) from all_days where app_version = n.version) as installs,
               (select count(*) from all_latest where app_version = n.version) as current,
               (select coalesce(sum(count), 0) from all_perf where app_version = n.version and metric = 'startup') as launches,
               (select coalesce(sum(count), 0) from all_errs where app_version = n.version and code = 'unclean_exit') as unclean_exits,
               (select coalesce(sum(count), 0) from all_errs where app_version = n.version and code <> 'unclean_exit') as errors,
               (select jsonb_agg(x order by x.day) from (
                  select day, sum(count) as launches from all_perf
                  where app_version = n.version and metric = 'startup' group by day) x) as days,
               (select jsonb_object_agg(m.metric, jsonb_build_object('samples', m.samples, 'avg_ms', m.avg_ms, 'max_ms', m.max_ms)) from (
                  select metric, sum(count) as samples, round(sum(total_ms)::numeric / nullif(sum(count), 0)) as avg_ms, max(max_ms) as max_ms
                  from all_perf where app_version = n.version group by metric) m) as performance
        from (select app_version as version from all_days union select app_version from all_perf union select app_version from all_errs) n
      ) v), '[]'::jsonb)
  ) into result;

  return result;
end;
$$;
