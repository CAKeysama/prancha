// O que o painel conclui dos números. Só funções puras, sem tela e sem rede: tests/admin-analise.test.ts confere.
// Os limites daqui estão explicados em docs/TELEMETRY.md; mude os dois juntos.

export const LIMITS = {
  /** Com menos usos que isto, uma porcentagem engana: o painel escreve "3 de 7". */
  percentFrom: 20,
  /** Fontes: erros mínimos e fatia dos pedidos que falhou. */
  sourceErrors: 2,
  sourceRate: 0.2,
  /** Aberturas em que o app não tinha fechado direito. */
  uncleanCount: 2,
  uncleanRate: 0.1,
  /** Espera média, em ms, e medições mínimas para falar dela. */
  slowMs: { startup: 2000, explore_results: 5000, series_open: 5000, chapter_open: 5000 },
  slowSamples: 5,
  /** Dias sem envio nenhum, dias sem uma plataforma que já mandou, e dias de folga depois do primeiro instalador dela. */
  silentDays: 5,
  platformSilentDays: 14,
  platformGraceDays: 3,
};

/**
 * Nestas versões, abrir o app pela primeira vez depois de atualizar também contava como "não fechou direito".
 * A correção saiu na 0.19.3 e só chegou à linha seguinte na 0.21.1: as prévias 0.20.0 e 0.21.0 não a têm.
 */
export const countsUpdates = (version) =>
  compareVersions(version, "0.19.3") < 0 || (compareVersions(version, "0.20.0") >= 0 && compareVersions(version, "0.21.1") < 0);

/**
 * Em quais versões "não fechou direito" quer dizer queda. No Android, antes da 0.22.3, o sistema encerrar o app parado também
 * marcava. O relatório não separa as marcas por plataforma e versão: se alguma veio do Android, as versões até lá ficam em dúvida.
 */
export function trustsUnclean(report) {
  const android = (report.topErrors ?? []).some((e) => e.code === "unclean_exit" && (e.platforms ?? []).includes("android"));
  return (version) => !countsUpdates(version) && !(android && compareVersions(version, "0.22.3") < 0);
}

export const METRICS = { startup: "Abrir o app", explore_results: "Explorar", series_open: "Abrir obra", chapter_open: "Abrir capítulo" };
export const PLATFORMS = { windows: "Windows", android: "Android", linux: "Linux", macos: "macOS" };

const DAY_MS = 86_400_000;
const nf = new Intl.NumberFormat("pt-BR");
const num = (v) => Number(v ?? 0);
const dayNumber = (day) => Math.floor(Date.parse(`${day}T00:00:00Z`) / DAY_MS);
const isoDay = (n) => new Date(n * DAY_MS).toISOString().slice(0, 10);

export const plural = (n, one, many) => `${nf.format(n)} ${n === 1 ? one : many}`;
export const shortDay = (day) => `${day.slice(8, 10)}/${day.slice(5, 7)}`;

export function compareVersions(a, b) {
  const pa = a.split(".").map(Number);
  const pb = b.split(".").map(Number);
  for (let i = 0; i < 3; i++) if (pa[i] !== pb[i]) return pa[i] - pb[i];
  return 0;
}

/** "8 de 14"; com volume suficiente, "40% (17 de 43)". Com substantivo: "8 de 14 aberturas" e "40% das aberturas (17 de 43)". */
export function share(part, total, noun = "", of = "") {
  const text = `${nf.format(part)} de ${nf.format(total)}`;
  if (total < LIMITS.percentFrom) return noun ? `${text} ${noun}` : text;
  return `${Math.round((100 * part) / total)}%${noun ? ` ${of} ${noun}` : ""} (${text})`;
}

export function duration(ms) {
  const s = num(ms) / 1000;
  const digits = s < 1 ? 2 : s < 10 ? 1 : 0;
  return `${s.toLocaleString("pt-BR", { minimumFractionDigits: digits, maximumFractionDigits: digits })} s`;
}

export function ago(iso, now = new Date()) {
  const minutes = Math.max(0, Math.round((now - new Date(iso)) / 60_000));
  if (minutes < 60) return minutes < 2 ? "agora há pouco" : `há ${minutes} min`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `há ${plural(hours, "hora", "horas")}`;
  return `há ${plural(Math.round(hours / 24), "dia", "dias")}`;
}

/** O nome legível de `eu.kanade.tachiyomi.extension.pt.mangalivre/2834…`: "mangalivre", em "pt". */
export function sourceName(id) {
  const [extension, source = ""] = id.split("/");
  const mihon = /^eu\.kanade\.tachiyomi\.extension\.([a-z-]+)\.(.+)$/.exec(extension);
  if (mihon) return { name: mihon[2], lang: mihon[1] === "all" ? "" : mihon[1] };
  return { name: extension, lang: /^[a-z]{2}(-[a-z]{2,4})?$/.test(source) ? source : "" };
}

/** Duas fontes da mesma extensão teriam o mesmo nome: nesse caso, o identificador da fonte entra junto. */
export function sourceLabels(ids) {
  const seen = new Map();
  for (const id of ids) {
    const { name, lang } = sourceName(id);
    seen.set(`${name}|${lang}`, (seen.get(`${name}|${lang}`) ?? 0) + 1);
  }
  return new Map(ids.map((id) => {
    const { name, lang } = sourceName(id);
    return [id, { name: seen.get(`${name}|${lang}`) > 1 ? `${name} ${id.split("/")[1]?.slice(0, 6) ?? ""}`.trim() : name, lang }];
  }));
}

export const tooManyUnclean = (unclean, launches) => unclean >= LIMITS.uncleanCount && unclean / Math.max(1, launches) >= LIMITS.uncleanRate;

/** As aberturas depois de um fechamento errado: `count` de `launches` nas versões confiáveis, e `doubtful` nas outras. */
export function uncleanExits(report) {
  const rows = (report.versionStats ?? []).filter((v) => !report.version || v.version === report.version);
  const sum = (list, key) => list.reduce((total, v) => total + num(v[key]), 0);
  const trusted = trustsUnclean(report);
  const sure = rows.filter((v) => trusted(v.version));
  return { launches: sum(sure, "launches"), count: sum(sure, "unclean_exits"), doubtful: sum(rows, "unclean_exits") - sum(sure, "unclean_exits") };
}

/** Os dias em que só abriram versões em dúvida: a marca de fechamento errado deles não prova uma queda. */
export function doubtfulDays(report) {
  const trusted = trustsUnclean(report);
  const sure = new Map();
  for (const v of (report.versionStats ?? []).filter((x) => !report.version || x.version === report.version)) {
    for (const d of v.days ?? []) sure.set(d.day, sure.get(d.day) || trusted(v.version));
  }
  return new Set([...sure].filter(([, ok]) => !ok).map(([day]) => day));
}

/** Um dia com uso pode não ter abertura nenhuma: o app já estava aberto desde antes. */
export const usedDays = (report) => (report.daily ?? []).filter((d) => num(d.launches) > 0 || num(d.installs) > 0);

export const sourceFails = (errors, uses) => errors >= LIMITS.sourceErrors && uses > 0 && errors / uses >= LIMITS.sourceRate;
export const sourceUses = (s) => num(s.queries) + num(s.opens) + num(s.chapters);

const CODES = {
  unclean_exit: "O app não tinha fechado direito",
  uncaught_error: "Erro não tratado na interface",
  unhandled_rejection: "Operação da interface falhou sem tratamento",
  source_error: "A fonte devolveu erro",
  source_failed: "A fonte falhou",
  source_protected: "O site barrou a fonte com proteção contra robôs",
  source_data: "A fonte mandou dados que o app não entendeu",
  source_network: "O site da fonte não respondeu",
  source_authentication: "A fonte pede login",
  source_unsupported: "A fonte usa algo que o Prancha não suporta",
  source_not_found: "A fonte não está mais instalada",
  network: "Sem resposta da rede",
  timeout: "O pedido demorou demais",
  chapter_not_found: "O capítulo não existe mais",
  extension_crashed: "A extensão quebrou",
  extension_load: "A extensão não carregou",
  extension_timeout: "A extensão demorou demais",
  extension_memory: "A extensão passou do limite de memória",
  extension_fuel: "A extensão passou do limite de processamento",
  database: "Falha no banco de dados",
  file_missing: "Arquivo não encontrado",
  permission_denied: "Sem permissão no arquivo",
  io: "Falha ao ler ou gravar arquivo",
};
const SCREENS = { reader: "O leitor quebrou", app: "O app inteiro quebrou", page: "Uma tela quebrou" };
const PLACES = { series_open: "ao abrir uma obra" };

/** Uma falha em palavras. Código que o painel não conhece aparece como veio, sem inventar o que significa. */
export function errorTitle(e) {
  const screen = /^render_(.+)$/.exec(e.code);
  const text = screen ? (SCREENS[screen[1]] ?? `A tela ${screen[1]} quebrou`) : CODES[e.code];
  const place = PLACES[e.component];
  const http = num(e.http_status) ? ` (HTTP ${e.http_status})` : "";
  return `${text ?? `${e.component} / ${e.code}`}${text && place ? ` ${place}` : ""}${http}`;
}

/** Junta os dias em grupos iguais, do fim para o começo, para caberem em `maxColumns` colunas. */
export function bins(from, to, maxColumns) {
  const start = dayNumber(from);
  const end = dayNumber(to);
  const days = end - start + 1;
  const size = [1, 2, 7, 14, 30].find((s) => Math.ceil(days / s) <= maxColumns) ?? 30;
  const out = [];
  for (let last = end; last >= start; last -= size) out.unshift({ from: isoDay(Math.max(start, last - size + 1)), to: isoDay(last) });
  const indexOf = (day) => out.findIndex((b) => day >= b.from && day <= b.to);
  return { size, columns: out, indexOf };
}

/** As versões da tabela: as que apareceram no período e a última oficial, mesmo que ninguém esteja nela. */
export function versionRows(report, releases) {
  const official = new Map((releases ?? []).map((r) => [r.version, r.publishedAt?.slice(0, 10)]));
  const rows = (report.versionStats ?? []).map((v) => ({ ...v, published: official.get(v.version) ?? null }));
  const latest = [...official.keys()].sort(compareVersions).at(-1);
  if (latest && !rows.some((r) => r.version === latest)) {
    rows.push({ version: latest, installs: 0, current: 0, launches: 0, unclean_exits: 0, errors: 0, days: [], performance: null, published: official.get(latest) });
  }
  return { latest: latest ?? null, rows: rows.sort((a, b) => compareVersions(b.version, a.version)) };
}

/**
 * O relatório de uma versão só. O banco filtra os dias pela última versão usada em cada um, então quem atualizou no meio do
 * dia conta errado; versionStats e as falhas são exatas por versão, e é delas que saem as aberturas e as quedas.
 */
export function focus(report, version) {
  const row = version && (report.versionStats ?? []).find((v) => v.version === version);
  if (!row) return report;
  const launches = new Map((row.days ?? []).map((d) => [d.day, num(d.launches)]));
  const unclean = (report.topErrors ?? []).find((e) => e.code === "unclean_exit")?.by_day ?? {};
  return {
    ...report,
    version,
    totals: { ...report.totals, launches: num(row.launches), unclean_exits: num(row.unclean_exits), installs: Math.max(num(report.totals.installs), num(row.launches) ? 1 : 0) },
    daily: (report.daily ?? []).map((d) => ({ ...d, launches: launches.get(d.day) ?? 0, unclean_exits: num(unclean[d.day]) })),
  };
}

/** Os totais do período anterior, só quando já havia telemetria nele todo. */
export function previousTotals(report) {
  const p = report.previous;
  return p && !report.version && report.since && report.since <= p.from ? p : null;
}

/**
 * O que merece atenção, do mais urgente para o menos: dados que não chegam, quedas, fontes que falham, outras falhas e
 * esperas longas. Com uma versão escolhida (focus), só o que é dela. Cada item traz o fato (title), a prova (detail) e a seção onde continuar (where).
 */
export function findings(report, releases, now = new Date()) {
  const out = [];
  const today = Math.floor(now.getTime() / DAY_MS);
  const all = !report.version;

  if (all && report.lastReceived) {
    const days = Math.floor((now - new Date(report.lastReceived)) / DAY_MS);
    if (days >= LIMITS.silentDays) out.push({ id: "silent", where: "dias", title: `Nenhum envio há ${days} dias`, detail: "Ninguém abriu o app ou o servidor está recusando os envios." });
  } else if (all && report.since) {
    out.push({ id: "silent", where: "dias", title: "Nenhum envio nos últimos 30 dias", detail: "Ninguém abriu o app ou o servidor está recusando os envios." });
  }

  const seen = new Map((report.platformsSeen ?? []).map((p) => [p.platform, p]));
  for (const [platform, kind] of all ? [["windows", "exe"], ["android", "apk"]] : []) {
    const first = (releases ?? []).filter((r) => r.assets?.some((a) => a.kind === kind)).map((r) => r.publishedAt.slice(0, 10)).sort()[0];
    const last = seen.get(platform)?.last_day;
    if (!last && first && today - dayNumber(first) >= LIMITS.platformGraceDays) {
      out.push({ id: `platform-${platform}`, where: "dias", title: `Nenhum dado do ${PLATFORMS[platform]} até hoje`, detail: `O instalador saiu em ${shortDay(first)}. Confira se o servidor aceita os envios dele.` });
    } else if (last && today - dayNumber(last) >= LIMITS.platformSilentDays) {
      out.push({ id: `platform-${platform}`, where: "dias", title: `${PLATFORMS[platform]} parou de mandar dados`, detail: `O último dia com uso foi ${shortDay(last)}.` });
    }
  }

  // Só as versões em que a marca quer dizer queda: as outras fariam um alarme falso.
  const unclean = uncleanExits(report);
  if (tooManyUnclean(unclean.count, unclean.launches)) {
    const newest = all && [...(report.versionStats ?? [])].sort((a, b) => compareVersions(b.version, a.version)).filter((v) => num(v.launches) > 0 && trustsUnclean(report)(v.version))[0];
    out.push({
      id: "unclean", where: "versoes", title: `O app não tinha fechado direito em ${share(unclean.count, unclean.launches, "aberturas", "das")}`,
      detail: [
        newest && `Na mais nova em uso, ${newest.version}: ${nf.format(num(newest.unclean_exits))} de ${nf.format(num(newest.launches))}.`,
        unclean.doubtful > 0 && `Sem contar ${nf.format(unclean.doubtful)} de versões antigas, em que a marca não prova uma queda.`,
      ].filter(Boolean).join(" "),
    });
  }

  const labels = sourceLabels((report.sources ?? []).map((s) => s.source));
  const failing = (report.sources ?? [])
    .map((s) => ({ s, uses: sourceUses(s), errors: num(s.errors) }))
    .filter((x) => sourceFails(x.errors, x.uses))
    .sort((a, b) => b.errors - a.errors || b.errors / b.uses - a.errors / a.uses);
  for (const { s, uses, errors } of failing.slice(0, 3)) {
    out.push({ id: `source-${s.source}`, where: "fontes", title: `${labels.get(s.source).name} falhou em ${share(errors, uses, "pedidos", "dos")}`, detail: `${plural(num(s.installs), "instalação usa", "instalações usam")} esta fonte. Último uso em ${shortDay(s.last_day)}.` });
  }

  // As falhas de fontes já aparecem por fonte, e a saída inesperada tem o item dela.
  for (const e of (report.topErrors ?? []).filter((x) => x.category !== "source" && x.category !== "crash").slice(0, 3)) {
    out.push({ id: `error-${e.component}-${e.code}-${num(e.http_status)}`, where: "falhas", title: `${errorTitle(e)}: ${plural(num(e.errors), "vez", "vezes")}`, detail: `${plural(num(e.installs), "instalação", "instalações")}, ${versionSpan(e)}.` });
  }

  const slow = (report.performance ?? [])
    .filter((p) => LIMITS.slowMs[p.metric] && num(p.samples) >= LIMITS.slowSamples && num(p.avg_ms) >= LIMITS.slowMs[p.metric])
    .sort((a, b) => num(b.avg_ms) - num(a.avg_ms));
  for (const p of slow) {
    out.push({ id: `slow-${p.metric}`, where: "versoes", title: `${METRICS[p.metric]} leva ${duration(p.avg_ms)} em média`, detail: `Em ${plural(num(p.samples), "medição", "medições")}; a pior levou ${duration(p.max_ms)}.` });
  }
  return out;
}

export const versionSpan = (e) => (e.first_version === e.last_version ? `na ${e.first_version}` : `da ${e.first_version} à ${e.last_version}`);

/** O painel inteiro em texto, para colar numa conversa ou numa issue. Só totais, como na tela. */
export function snapshot(report, releases, { now = new Date() } = {}) {
  const t = report.totals;
  const line = (cells) => `| ${cells.join(" | ")} |`;
  const table = (head, rows) => (rows.length ? [line(head), line(head.map(() => "---")), ...rows.map(line)] : ["Nada no período."]);
  const time = (v, metric) => (v.performance?.[metric] ? `${duration(v.performance[metric].avg_ms)} (${num(v.performance[metric].samples)}×, pior ${duration(v.performance[metric].max_ms)})` : "");
  const previous = previousTotals(report);
  const { rows, latest } = versionRows(report, releases);
  const items = findings(report, releases, now);
  const labels = sourceLabels((report.sources ?? []).map((s) => s.source));
  const { doubtful } = uncleanExits(report);
  const unsure = doubtfulDays(report);
  const trusted = trustsUnclean(report);
  const mark = (n, isDoubtful) => (num(n) && isDoubtful ? `${num(n)} (pode não ser queda)` : num(n));
  const official = releases ? `Última versão oficial: ${latest ?? "nenhuma"}.` : "O GitHub não respondeu: não dá para dizer quais versões são oficiais nem se falta alguma plataforma.";
  return [
    `# Telemetria do Prancha, ${report.period.from} a ${report.period.to}${report.version ? `, só a ${report.version}` : ""}`,
    "",
    `Só instalações que aceitaram a telemetria. Dias em UTC. Último envio: ${report.lastReceived ? `${new Date(report.lastReceived).toISOString().slice(0, 16).replace("T", " ")} UTC` : "nenhum em 30 dias"}. ${official}`,
    `${plural(num(t.installs), "instalação", "instalações")}, ${plural(num(t.launches), "abertura", "aberturas")}, ${nf.format(num(t.unclean_exits))} depois de o app não fechar direito.`,
    ...(doubtful ? [`${doubtful >= num(t.unclean_exits) ? "Todas" : `Dessas, ${nf.format(doubtful)}`} em versões que marcavam assim também a primeira abertura depois de atualizar o app (até a 0.19.2, a 0.20.0 e a 0.21.0) ou, no Android, o sistema encerrar o app parado (antes da 0.22.3): não provam uma queda.`] : []),
    ...(previous ? [`Período anterior (${previous.from} a ${previous.to}): ${nf.format(num(previous.installs))} instalações, ${nf.format(num(previous.launches))} aberturas, ${nf.format(num(previous.unclean_exits))} depois de não fechar direito.`] : []),
    `Plataformas desde ${report.since ?? "sempre"}: ${(report.platformsSeen ?? []).map((p) => `${PLATFORMS[p.platform] ?? p.platform} ${num(p.installs)} (último dia ${p.last_day})`).join(", ") || "nenhuma"}.`,
    "", "## Para olhar", "",
    ...(items.length ? items.map((f) => `- ${f.title}. ${f.detail}`.trimEnd()) : ["Nada fora do esperado."]),
    "", "## Versões", "",
    ...table(
      ["Versão", "Publicada", "Nela agora", "Aberturas", "Não fechou direito antes", "Outras falhas", ...Object.values(METRICS)],
      rows.map((v) => [v.version, v.published ?? (releases ? "prévia" : "não consultado"), num(v.current), num(v.launches), mark(v.unclean_exits, !trusted(v.version)), num(v.errors), ...Object.keys(METRICS).map((m) => time(v, m))]),
    ),
    "", "Os tempos são médias dos pedidos que deram certo. Explorar mede até a primeira obra aparecer; antes da 0.23.0, até a página inteira ser conferida, então não compare os dois. Abrir obra inclui também as que abriram com os dados guardados depois de a fonte falhar. \"Nela agora\" conta as instalações em que esta foi a última versão usada no período.",
    "", "## Fontes", "",
    ...table(["Fonte", "Listas e buscas", "Obras", "Capítulos", "Erros", "Instalações", "Último uso"], (report.sources ?? []).map((s) => [`${labels.get(s.source).name} (${s.source})`, num(s.queries), num(s.opens), num(s.chapters), num(s.errors), num(s.installs), s.last_day])),
    "", "Antes da 0.23.0, uma obra que abriu com os dados guardados porque a fonte falhou conta como erro aqui, mas não aparece em Falhas.",
    "", "## Falhas", "",
    ...table(["Falha", "Código", "Vezes", "Instalações", "Plataformas", "Versões", "Primeiro dia", "Último dia"], (report.topErrors ?? []).map((e) => [errorTitle(e), `${e.category}/${e.component}/${e.code}`, num(e.errors), num(e.installs), (e.platforms ?? []).map((p) => PLATFORMS[p] ?? p).join(", "), versionSpan(e), e.first_day, e.last_day])),
    "", "## Dias com uso", "",
    ...table(["Dia", "Instalações", "Aberturas", "Não fechou direito antes"], usedDays(report).map((d) => [d.day, num(d.installs), num(d.launches), mark(d.unclean_exits, unsure.has(d.day))])),
    "",
  ].join("\n");
}
