// Painel da telemetria. Login pelo Supabase Auth (link mágico, sem senha e sem cadastro aberto) e números
// agregados de /api/telemetry/report. Quem decide se a pessoa é administradora é o banco (telemetry_report).
// Nenhum dado vindo do servidor entra como HTML: tudo vira texto com textContent. O que os números querem dizer
// fica em analise.js; aqui, só a tela.
import {
  LIMITS, METRICS, PLATFORMS, ago, bins, compareVersions, doubtfulDays, duration, errorTitle, findings, focus, plural,
  previousTotals, share, shortDay, snapshot, sourceFails, sourceLabels, sourceUses, tooManyUnclean, trustsUnclean, usedDays, versionRows,
} from "./analise.js";

const $ = (id) => document.getElementById(id);
const SESSION_KEY = "prancha.admin.session";
const SVG = "http://www.w3.org/2000/svg";
const nf = new Intl.NumberFormat("pt-BR");
const num = (v) => Number(v ?? 0);

let config = null;
let session = null;
let report = null;
/** Versões oficiais, de /api/github-metrics (dados públicos do GitHub). Sem elas o painel funciona, sem as datas, e avisa no rodapé. */
let releases = null;
let loading = false;

// ---------------------------------------------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------------------------------------------

function fill(el, attrs, children) {
  for (const [k, v] of Object.entries(attrs)) {
    if (v === null || v === undefined || v === false) continue;
    if (k.startsWith("on")) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v === true ? "" : String(v));
  }
  for (const c of children.flat()) if (c !== null && c !== undefined && c !== false) el.append(c instanceof Node ? c : String(c));
  return el;
}
const h = (tag, attrs = {}, ...children) => fill(document.createElement(tag), attrs, children);
const s = (tag, attrs = {}, ...children) => fill(document.createElementNS(SVG, tag), attrs, children);

function show(id) {
  for (const section of ["booting", "login", "fatal", "dash"]) $(section).hidden = section !== id;
  $("tools").hidden = id !== "dash";
}

function fatal(title, text) {
  $("fatal-title").textContent = title;
  $("fatal-text").textContent = text;
  show("fatal");
}

/** Detalhe ao apontar ou tocar. Nada que só exista aqui: as tabelas e o texto copiado trazem o mesmo. */
const tip = $("tip");
function withTip(el, lines) {
  const place = (e) => {
    tip.replaceChildren(...lines.map((line, i) => h("div", {}, i === 0 ? h("b", {}, line) : line)));
    tip.hidden = false;
    tip.style.left = `${Math.min(innerWidth - tip.offsetWidth - 8, Math.max(8, e.clientX - tip.offsetWidth / 2))}px`;
    tip.style.top = `${e.clientY - tip.offsetHeight - 14 > 0 ? e.clientY - tip.offsetHeight - 14 : e.clientY + 18}px`;
  };
  el.addEventListener("pointermove", place);
  el.addEventListener("pointerdown", place);
  el.addEventListener("pointerleave", () => (tip.hidden = true));
  return el;
}
addEventListener("scroll", () => (tip.hidden = true), { passive: true });

const period = () => Number(document.querySelector("#f-period input:checked").value);

// ---------------------------------------------------------------------------------------------------------------
// Peças
// ---------------------------------------------------------------------------------------------------------------

/** headers: [texto, classe]. Cada linha: { cells, current } e cada célula: texto, nó ou { value, class }. A primeira é o nome da linha. */
function table(headers, rows, foot) {
  const cell = (c, i) => {
    const { value, class: extra } = c !== null && typeof c === "object" && !(c instanceof Node) ? c : { value: c };
    const classes = [headers[i][1], extra].filter(Boolean).join(" ").replace("wide", "").trim();
    return h(i === 0 ? "th" : "td", { class: classes || null, scope: i === 0 ? "row" : null }, value);
  };
  return h("div", { class: "scroll" }, h("table", {},
    h("thead", {}, h("tr", {}, headers.map(([text, cls]) => h("th", { class: cls, scope: "col" }, text)))),
    h("tbody", {}, rows.map((r) => h("tr", { "aria-current": r.current ? "true" : null }, r.cells.map(cell)))),
    foot ? h("tfoot", {}, h("tr", {}, foot.map(cell))) : null,
  ));
}

const count = (v) => ({ value: nf.format(num(v)), class: num(v) ? null : "zero" });
/** Fechamentos errados. Os de versões em que a marca não prova uma queda ficam apagados, com a explicação ao apontar. */
const exits = (v, unsure, wrong = false) => {
  if (!num(v)) return count(0);
  if (!unsure) return { value: nf.format(num(v)), class: wrong ? "wrong" : null };
  return { value: withTip(h("span", {}, nf.format(num(v))), ["Pode não ter sido uma queda", "Versões antigas marcavam assim também uma atualização ou o Android encerrando o app parado"]), class: "few" };
};
const block = (id, title, ...content) => h("section", { class: "block", id }, h("h2", {}, title), ...content);
const none = (text) => h("p", { class: "none" }, text);

/** Colunas pequenas na mesma linha do tempo do período. `max` é o mesmo em todas as linhas de uma tabela, para comparar. */
function strip(byDay, grid, max, cls) {
  const totals = grid.columns.map(() => 0);
  for (const [day, value] of byDay) {
    const i = grid.indexOf(day);
    if (i >= 0) totals[i] += num(value);
  }
  const n = grid.columns.length;
  const svg = s("svg", { class: "strip", viewBox: `0 0 ${n * 10} 18`, preserveAspectRatio: "none", "aria-hidden": "true" });
  svg.append(s("line", { class: "axis", x1: 0, x2: n * 10, y1: 17.5, y2: 17.5, "vector-effect": "non-scaling-stroke" }));
  totals.forEach((v, i) => {
    if (!v) return;
    const height = Math.max(4, (17 * v) / max);
    svg.append(s("rect", { class: cls, x: i * 10 + 1, y: 17 - height, width: 8, height }));
  });
  return svg;
}
const stripMax = (rows, grid) => Math.max(1, ...rows.flatMap((byDay) => {
  const totals = new Map();
  for (const [day, value] of byDay) totals.set(grid.indexOf(day), (totals.get(grid.indexOf(day)) ?? 0) + num(value));
  return [...totals.values()];
}));

// ---------------------------------------------------------------------------------------------------------------
// Seções
// ---------------------------------------------------------------------------------------------------------------

function answer(r) {
  const t = r.totals;
  const installs = num(t.installs);
  const launches = num(t.launches);
  const previous = previousTotals(r);
  const span = period();
  const platforms = Object.entries(PLATFORMS)
    .map(([id, name]) => [name, r.platforms.find((p) => p.platform === id)?.installs, r.platformsSeen.some((p) => p.platform === id)])
    .filter(([name, , seen]) => seen || name === "Windows" || name === "Android");
  const items = findings(r, releases);
  const version = r.version;
  const what = version ? `a ${version},` : "o Prancha";
  return h("div", { class: "answer" },
    h("div", {},
      h("h1", {}, launches ? `${plural(installs, "instalação abriu", "instalações abriram")} ${what} ${plural(launches, "vez", "vezes")} em ${span} dias` : `Ninguém abriu ${version ? `a ${version}` : what} com telemetria em ${span} dias`),
      previous ? h("p", { class: "muted" }, `Nos ${span} dias antes: ${plural(num(previous.installs), "instalação", "instalações")} e ${plural(num(previous.launches), "abertura", "aberturas")}.`) : null,
      h("dl", { class: "platforms" }, platforms.map(([name, n]) => h("div", {}, h("dt", {}, name), h("dd", {}, nf.format(num(n)))))),
      days(r),
    ),
    h("div", { class: "look" },
      h("h2", {}, "Para olhar"),
      items.length
        ? h("ul", {}, items.map((f) => h("li", {}, h("a", { href: `#${f.where}` }, h("strong", {}, f.title), f.detail ? h("span", {}, f.detail) : null))))
        : none("Nada fora do esperado neste período."),
    ),
  );
}

/** Um quadrado por abertura. Quando não cabem mais quadrados, vira coluna com a escala ao lado. */
function drawDays(r, host) {
  const width = host.clientWidth;
  if (!width) return;
  const grid = bins(r.period.from, r.period.to, Math.floor(width / 9));
  const columns = grid.columns.map((c) => ({ ...c, installs: 0, launches: 0, unclean: 0, unsure: 0, releases: [] }));
  const unsure = doubtfulDays(r);
  for (const d of r.daily) {
    const c = columns[grid.indexOf(d.day)];
    if (!c) continue;
    c.installs = Math.max(c.installs, num(d.installs));
    c.launches += num(d.launches);
    c[unsure.has(d.day) ? "unsure" : "unclean"] += num(d.unclean_exits);
  }
  for (const release of releases ?? []) {
    const c = columns[grid.indexOf(release.publishedAt.slice(0, 10))];
    if (c) c.releases.push(release.version);
  }
  const max = Math.max(1, ...columns.map((c) => c.launches));
  const cell = (step) => Math.min(18, step - 2);
  const squares = max * (cell(width / columns.length) + 2) <= 190;
  const left = squares ? 0 : nf.format(max).length * 7 + 8;
  const step = (width - left) / columns.length;
  const size = squares ? cell(step) : step - 2;
  const plot = squares ? Math.max(40, max * (size + 2)) : 170;
  const top = 24;
  const base = top + plot;
  const svg = s("svg", { width, height: base + 24, viewBox: `0 0 ${width} ${base + 24}`, role: "img", "aria-label": "Aberturas do app por dia. Os números estão em Ver os números, logo abaixo." });
  if (!squares) {
    svg.append(s("text", { x: 0, y: top + 5 }, nf.format(max)), s("text", { x: 0, y: base + 4 }, "0"));
  }

  // Os rótulos das versões entram do mais novo para o mais antigo e somem quando encostariam no vizinho.
  let labelLimit = Infinity;
  let dateLimit = Infinity;
  for (let i = columns.length - 1; i >= 0; i--) {
    const c = columns[i];
    const x = left + i * step + step / 2;
    c.releases.sort(compareVersions);
    if (c.releases.length) {
      svg.append(s("line", { class: "tick", x1: x, x2: x, y1: top - 6, y2: base }));
      const label = c.releases.at(-1);
      const half = label.length * 3.4;
      const at = Math.min(width - half, Math.max(left + half, x));
      if (at + half + 6 < labelLimit) {
        svg.append(s("text", { class: "release", x: at, y: top - 11, "text-anchor": "middle" }, label));
        labelLimit = at - half;
      }
    }
    const every = Math.max(1, Math.ceil(56 / step));
    if ((columns.length - 1 - i) % every === 0) {
      const at = Math.min(width - 15, Math.max(left + 15, x));
      if (at + 15 + 8 < dateLimit) {
        svg.append(s("text", { x: at, y: base + 18, "text-anchor": "middle" }, shortDay(c.to)));
        dateLimit = at - 15;
      }
    }
    if (squares) {
      for (let n = 0; n < c.launches; n++) {
        svg.append(s("rect", { class: n < c.unclean ? "bad" : n < c.unclean + c.unsure ? "unsure" : "open", x: x - size / 2, y: base - (n + 1) * (size + 2), width: size, height: size, rx: size > 10 ? 2 : 1 }));
      }
    } else {
      const bad = (plot * Math.min(c.unclean, c.launches)) / max;
      const marked = (plot * Math.min(c.unclean + c.unsure, c.launches)) / max;
      const all = (plot * c.launches) / max;
      if (all > marked) svg.append(s("rect", { class: "open", x: x - size / 2, y: base - all, width: size, height: Math.max(1, all - marked - (marked ? 1 : 0)) }));
      if (marked > bad) svg.append(s("rect", { class: "unsure", x: x - size / 2, y: base - marked, width: size, height: Math.max(1, marked - bad - (bad ? 1 : 0)) }));
      if (bad) svg.append(s("rect", { class: "bad", x: x - size / 2, y: base - bad, width: size, height: bad }));
    }
  }
  svg.append(s("line", { class: "axis", x1: left, x2: width, y1: base + 0.5, y2: base + 0.5 }));
  columns.forEach((c, i) => {
    const label = c.from === c.to ? shortDay(c.from) : `${shortDay(c.from)} a ${shortDay(c.to)}`;
    svg.append(withTip(s("rect", { class: "hit", x: left + i * step, y: 0, width: step, height: base }), [
      label,
      ...(c.launches ? [plural(c.launches, "abertura", "aberturas"), c.from === c.to ? plural(c.installs, "instalação", "instalações") : `até ${plural(c.installs, "instalação", "instalações")} por dia`] : ["Nenhuma abertura"]),
      ...(c.unclean ? [`${nf.format(c.unclean)} depois de não fechar direito`] : []),
      ...(c.unsure ? [`${nf.format(c.unsure)} com marca que pode não ser queda`] : []),
      ...(c.releases.length ? [`Saiu a ${c.releases.join(", ")}`] : []),
    ]));
  });
  host.replaceChildren(svg);
}

function days(r) {
  const used = usedDays(r).reverse();
  const unsure = doubtfulDays(r);
  const has = (test) => used.some((d) => num(d.unclean_exits) && test(d.day));
  const swatch = (cls) => s("svg", { viewBox: "0 0 12 12", "aria-hidden": "true" }, s("rect", { class: cls, width: 12, height: 12, rx: 2 }));
  const line = s("svg", { viewBox: "0 0 12 12", "aria-hidden": "true" }, s("line", { class: "tick", x1: 6, x2: 6, y1: 0, y2: 12 }));
  return h("section", { class: "days", id: "dias" },
    h("h2", {}, "Aberturas por dia"),
    h("div", { id: "plot" }),
    h("div", { class: "key" },
      h("span", {}, swatch("open"), "Abriu normalmente"),
      has((day) => !unsure.has(day)) ? h("span", {}, swatch("bad"), "Abriu depois de não fechar direito") : null,
      has((day) => unsure.has(day)) ? h("span", {}, swatch("unsure"), "Marca antiga, pode não ter sido queda") : null,
      releases?.length ? h("span", {}, line, "Saiu uma versão") : null),
    used.length
      ? h("details", {}, h("summary", {}, "Ver os números"),
        table([["Dia"], ["Instalações", "n"], ["Aberturas", "n"], ["Depois de não fechar direito", "n"]],
          used.map((d) => ({ cells: [shortDay(d.day), count(d.installs), count(d.launches), exits(d.unclean_exits, unsure.has(d.day))] }))))
      : null,
  );
}

function wait(p, metric) {
  if (!p) return { value: "", class: "zero" };
  const samples = num(p.samples);
  const cls = samples < LIMITS.slowSamples ? "few" : num(p.avg_ms) >= LIMITS.slowMs[metric] ? "slow" : null;
  const text = h("span", {}, duration(p.avg_ms));
  return { value: withTip(text, [`${METRICS[metric]}: ${duration(p.avg_ms)} em média`, plural(samples, "medição", "medições"), `A pior levou ${duration(p.max_ms)}`]), class: cls };
}

function versions(r) {
  const { rows, latest } = versionRows(r, releases);
  if (!rows.length) return block("versoes", "Versões", none("Nenhuma versão em uso neste período."));
  const selected = r.version;
  const trusted = trustsUnclean(r);
  const grid = bins(r.period.from, r.period.to, 30);
  const byDay = (v) => (v.days ?? []).map((d) => [d.day, d.launches]);
  const max = stripMax(rows.map(byDay), grid);
  const metrics = Object.keys(METRICS);
  const total = num(rows.reduce((sum, v) => sum + num(v.current), 0));
  const overall = Object.fromEntries(r.performance.map((p) => [p.metric, p]));
  return block("versoes", "Versões", table(
    [["Versão"], ["Publicada"], ["Aberturas no período", "strip-cell"], ["Estão nela agora", "n wide"], ["Aberturas", "n"], ["Depois de não fechar direito", "n wide"], ["Outras falhas", "n wide"], ...metrics.map((m) => [METRICS[m], "n wide"])],
    rows.map((v) => ({
      current: v.version === selected,
      cells: [
        num(v.installs)
          ? h("button", { type: "button", class: "pick", "aria-pressed": String(v.version === selected), title: v.version === selected ? "Voltar a todas as versões" : `Ver só a ${v.version}`, onclick: () => pickVersion(v.version === selected ? "" : v.version) }, v.version)
          : v.version,
        { value: v.published ? `${shortDay(v.published)}${v.version === latest ? ", atual" : ""}` : releases ? "prévia" : "", class: "few" },
        strip(byDay(v), grid, max, "open"),
        count(v.current),
        count(v.launches),
        exits(v.unclean_exits, !trusted(v.version), tooManyUnclean(num(v.unclean_exits), num(v.launches))),
        count(v.errors),
        ...metrics.map((m) => wait(v.performance?.[m], m)),
      ],
    })),
    selected ? null : ["Todas", "", "", nf.format(total), nf.format(num(r.totals.launches)), nf.format(num(r.totals.unclean_exits)), nf.format(rows.reduce((sum, v) => sum + num(v.errors), 0)), ...metrics.map((m) => wait(overall[m], m))],
  ));
}

function sources(r) {
  if (!r.sources.length) return block("fontes", "Fontes", none("Nenhuma fonte usada neste período."));
  const labels = sourceLabels(r.sources.map((x) => x.source));
  const rows = [...r.sources].sort((a, b) => sourceUses(b) - sourceUses(a));
  const max = Math.max(1, ...rows.map(sourceUses));
  return block("fontes", "Fontes", table(
    [["Fonte"], ["Pedidos", "strip-cell"], ["Com erro"], ["Listas e buscas", "n"], ["Obras", "n"], ["Capítulos", "n"], ["Instalações", "n"], ["Último uso", "n"]],
    rows.map((x) => {
      const uses = sourceUses(x);
      const errors = num(x.errors);
      const { name, lang } = labels.get(x.source);
      const bad = Math.min(errors, uses);
      const bar = s("svg", { class: "strip", viewBox: `0 0 ${max} 18`, preserveAspectRatio: "none", "aria-hidden": "true" },
        s("rect", { class: "open", x: 0, y: 5, width: uses - bad, height: 8 }), s("rect", { class: "bad", x: uses - bad, y: 5, width: bad, height: 8 }));
      return {
        cells: [
          h("span", { title: x.source }, name, lang ? h("span", { class: "lang" }, lang) : null),
          withTip(bar, [name, plural(uses, "pedido", "pedidos"), plural(errors, "erro", "erros")]),
          { value: errors ? share(errors, uses) : `0 de ${nf.format(uses)}`, class: sourceFails(errors, uses) ? "wrong" : errors ? null : "zero" },
          count(x.queries), count(x.opens), count(x.chapters), count(x.installs), shortDay(x.last_day),
        ],
      };
    }),
  ));
}

function failures(r) {
  if (!r.topErrors.length) return block("falhas", "Falhas", none("Nenhuma falha neste período."));
  const grid = bins(r.period.from, r.period.to, 30);
  const byDay = (e) => Object.entries(e.by_day ?? {});
  const max = stripMax(r.topErrors.map(byDay), grid);
  return block("falhas", "Falhas", table(
    [["Falha", "text"], ["No período", "strip-cell"], ["Vezes", "n"], ["Instalações", "n"], ["Plataforma"], ["Versões"], ["Último dia", "n"]],
    r.topErrors.map((e) => ({
      cells: [
        h("span", {}, errorTitle(e), errorTitle(e).startsWith(`${e.component} /`) ? null : h("code", { class: "sub" }, `${e.component} / ${e.code}`)),
        strip(byDay(e), grid, max, "bad"),
        count(e.errors), count(e.installs),
        (e.platforms ?? []).map((p) => PLATFORMS[p] ?? p).join(", "),
        e.first_version === e.last_version ? e.first_version : `${e.first_version} a ${e.last_version}`,
        shortDay(e.last_day),
      ],
    })),
  ));
}

function render() {
  if (!report) return;
  $("report").replaceChildren(
    answer(report), versions(report), sources(report), failures(report),
    h("p", { class: "foot" }, "Só entra aqui quem aceitou enviar estatísticas. Os dias são contados em UTC.",
      releases ? null : " O GitHub não respondeu: faltam as datas das versões, quais são prévias e o aviso de plataforma sem dados. Atualize para tentar de novo."),
  );
  drawDays(report, $("plot"));
  freshness();
}

function freshness() {
  $("status").textContent = report?.lastReceived ? `Último envio ${ago(report.lastReceived)}` : "";
}

function pickVersion(version) {
  $("f-version").value = version;
  load();
}

// ---------------------------------------------------------------------------------------------------------------
// Sessão (Supabase Auth pela API REST, sem biblioteca)
// ---------------------------------------------------------------------------------------------------------------

function saveSession(value) {
  session = value;
  try {
    if (value) sessionStorage.setItem(SESSION_KEY, JSON.stringify(value));
    else sessionStorage.removeItem(SESSION_KEY);
  } catch {
    /* sem sessionStorage, a sessão dura até fechar a aba */
  }
}

function loadSession() {
  // Volta do link mágico: os tokens chegam no fragmento, que nunca vai ao servidor.
  if (location.hash.includes("access_token=")) {
    const p = new URLSearchParams(location.hash.slice(1));
    history.replaceState(null, "", location.pathname);
    const expiresIn = Number(p.get("expires_in") ?? 3600);
    return { access_token: p.get("access_token"), refresh_token: p.get("refresh_token"), expires_at: Date.now() / 1000 + expiresIn };
  }
  if (location.hash.includes("error")) {
    const p = new URLSearchParams(location.hash.slice(1));
    history.replaceState(null, "", location.pathname);
    $("login-note").textContent = p.get("error_description") ?? "O link expirou ou já foi usado. Peça outro.";
  }
  try {
    return JSON.parse(sessionStorage.getItem(SESSION_KEY) ?? "null");
  } catch {
    return null;
  }
}

async function auth(path, body, token) {
  const res = await fetch(`${config.supabaseUrl}/auth/v1/${path}`, {
    method: "POST",
    headers: { apikey: config.anonKey, "content-type": "application/json", ...(token ? { authorization: `Bearer ${token}` } : {}) },
    body: JSON.stringify(body ?? {}),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw Object.assign(new Error(data.msg ?? data.error_description ?? `HTTP ${res.status}`), { status: res.status });
  return data;
}

async function refreshSession() {
  if (!session?.refresh_token) return false;
  try {
    const data = await auth("token?grant_type=refresh_token", { refresh_token: session.refresh_token });
    saveSession({ access_token: data.access_token, refresh_token: data.refresh_token, expires_at: data.expires_at ?? Date.now() / 1000 + data.expires_in });
    return true;
  } catch {
    saveSession(null);
    return false;
  }
}

// ---------------------------------------------------------------------------------------------------------------
// Dados
// ---------------------------------------------------------------------------------------------------------------

function query() {
  const to = new Date();
  const from = new Date(to.getTime() - (period() - 1) * 86_400_000);
  const q = new URLSearchParams({ from: from.toISOString().slice(0, 10), to: to.toISOString().slice(0, 10) });
  if ($("f-version").value) q.set("version", $("f-version").value);
  return q;
}

async function loadReleases() {
  try {
    const res = await fetch("/api/github-metrics?only=releases", { signal: AbortSignal.timeout(10_000) });
    const list = (await res.json())?.releases?.releases;
    if (res.ok && Array.isArray(list)) releases = list;
  } catch {
    /* sem o GitHub, a tabela de versões fica sem as datas */
  }
}

let again = false;
async function load(retry = true) {
  if (loading) {
    // Trocou o filtro com um pedido em andamento: busca de novo quando ele terminar.
    again = true;
    return;
  }
  loading = true;
  $("refresh").disabled = true;
  $("report").setAttribute("aria-busy", "true");
  const version = $("f-version").value;
  try {
    if (session.expires_at && session.expires_at - Date.now() / 1000 < 60) await refreshSession();
    if (!session) return toLogin();
    const [res] = await Promise.all([
      fetch(`/api/telemetry/report?${query()}`, { headers: { authorization: `Bearer ${session.access_token}` } }),
      releases ? null : loadReleases(),
    ]);
    if (res.status === 401 && retry && (await refreshSession())) {
      loading = false;
      return await load(false);
    }
    if (res.status === 401) return toLogin("Sua sessão terminou. Entre de novo.");
    if (res.status === 403) {
      return fatal("Esta conta não é administradora", "O login funcionou, mas este e-mail não está na tabela telemetry.admins do Supabase.");
    }
    if (res.status === 503) return fatal("Painel ainda não configurado", "Faltam as variáveis do Supabase na Vercel. Veja docs/TELEMETRY.md.");
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const data = await res.json();
    if (!data.versionStats) return fatal("Falta atualizar o banco", "Aplique supabase/migrations/20261228060000_telemetry_painel.sql no SQL Editor do Supabase.");
    report = focus(data, version);
    fillVersions(report.allVersions ?? []);
    show("dash");
    render();
  } catch {
    if (report) {
      // Os números de antes continuam na tela; só o aviso muda.
      $("status").textContent = "Não atualizou: o servidor não respondeu";
    } else {
      fatal("Não foi possível carregar os dados", "O servidor ou o Supabase não respondeu.");
    }
  } finally {
    loading = false;
    $("refresh").disabled = false;
    $("report").removeAttribute("aria-busy");
    if (again) {
      again = false;
      if (session) load();
    }
  }
}

function fillVersions(list) {
  const select = $("f-version");
  const current = select.value;
  const options = [...list].sort(compareVersions).reverse();
  if (current && !options.includes(current)) options.unshift(current);
  select.replaceChildren(h("option", { value: "" }, "Todas as versões"), ...options.map((v) => h("option", { value: v }, v)));
  select.value = current;
}

function toLogin(note) {
  saveSession(null);
  if (note) $("login-note").textContent = note;
  show("login");
}

// ---------------------------------------------------------------------------------------------------------------
// Início
// ---------------------------------------------------------------------------------------------------------------

async function start() {
  try {
    const res = await fetch("/api/telemetry/config");
    if (res.status === 503) return fatal("Painel ainda não configurado", "Faltam SUPABASE_URL e SUPABASE_ANON_KEY nas variáveis da Vercel. Veja docs/TELEMETRY.md.");
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    config = await res.json();
  } catch {
    return fatal("Não foi possível abrir o painel", "O servidor não respondeu. Tente de novo em instantes.");
  }
  const restored = loadSession();
  if (!restored?.access_token) return toLogin();
  saveSession(restored);
  await load();
}

$("login-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const email = $("email").value.trim();
  $("login-submit").disabled = true;
  $("login-note").textContent = "Enviando…";
  try {
    // create_user: false — o login não cria contas. Só quem já existe no Supabase Auth recebe o link.
    await auth(`otp?redirect_to=${encodeURIComponent(`${location.origin}/admin`)}`, { email, create_user: false });
  } catch {
    /* A resposta é a mesma com ou sem conta, para não revelar quem é administrador. */
  }
  $("login-note").textContent = "Se este e-mail for de um administrador, o link chega em instantes.";
  $("login-submit").disabled = false;
});

$("logout").addEventListener("click", async () => {
  const token = session?.access_token;
  saveSession(null);
  report = null;
  if (token) await auth("logout", {}, token).catch(() => undefined);
  toLogin();
});

$("copy").addEventListener("click", async () => {
  const icon = $("copy").querySelector("use");
  try {
    await navigator.clipboard.writeText(snapshot(report, releases));
    icon.setAttribute("href", "/icons.svg#copiado");
    $("status").textContent = "Copiado";
  } catch {
    $("status").textContent = "O navegador não deixou copiar";
  }
  setTimeout(() => {
    icon.setAttribute("href", "/icons.svg#copiar");
    freshness();
  }, 2000);
});

$("f-period").addEventListener("change", () => load());
$("f-version").addEventListener("change", () => load());
$("refresh").addEventListener("click", () => load());
$("fatal-retry").addEventListener("click", () => {
  show("booting");
  start();
});

let redraw = 0;
addEventListener("resize", () => {
  cancelAnimationFrame(redraw);
  redraw = requestAnimationFrame(() => report && $("plot") && drawDays(report, $("plot")));
});

// Atualiza sozinho a cada 5 minutos com a aba à vista.
setInterval(() => {
  if (!document.hidden && session && report) load();
}, 5 * 60_000);

start();
