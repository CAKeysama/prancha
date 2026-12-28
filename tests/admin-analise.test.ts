// O que o painel da telemetria conclui dos números (site/admin/analise.js).
import { describe, expect, it } from "vitest";
// @ts-expect-error módulo em JS puro, sem tipos
import { bins, countsUpdates, doubtfulDays, duration, errorTitle, findings, focus, previousTotals, share, snapshot, sourceLabels, sourceName, trustsUnclean, versionRows } from "../site/admin/analise.js";

const NOW = new Date("2026-12-28T05:00:00Z");
const release = (version: string, day: string, kinds: string[]) => ({ version, publishedAt: `${day}T12:00:00Z`, assets: kinds.map((kind) => ({ kind })) });
const RELEASES = [release("0.19.3", "2026-12-27", ["exe", "apk"]), release("0.18.3", "2026-12-24", ["exe", "apk"]), release("0.14.2", "2026-12-17", ["exe"])];
const SOURCE = "eu.kanade.tachiyomi.extension.pt.mangalivre/2834885536325274328";

function report(extra: Record<string, unknown> = {}) {
  return {
    period: { from: "2026-12-27", to: "2026-12-28" },
    since: "2026-11-09",
    lastReceived: "2026-12-28T04:00:00Z",
    totals: { installs: 4, launches: 14, unclean_exits: 0 },
    previous: { from: "2026-12-25", to: "2026-12-26", installs: 1, launches: 2, unclean_exits: 0 },
    platforms: [{ platform: "windows", installs: 4 }],
    platformsSeen: [
      { platform: "windows", installs: 4, last_day: "2026-12-28" },
      { platform: "android", installs: 1, last_day: "2026-12-28" },
    ],
    versionStats: [
      { version: "0.18.3", installs: 1, current: 1, launches: 10, unclean_exits: 1, errors: 0, days: [{ day: "2026-12-27", launches: 10 }] },
      { version: "0.14.2", installs: 3, current: 3, launches: 4, unclean_exits: 0, errors: 0, days: [{ day: "2026-12-28", launches: 4 }] },
    ],
    daily: [{ day: "2026-12-27", installs: 1, launches: 10, unclean_exits: 1 }, { day: "2026-12-28", installs: 3, launches: 4, unclean_exits: 0 }],
    sources: [],
    topErrors: [],
    performance: [],
    ...extra,
  };
}
const ids = (r: unknown, releases: unknown = RELEASES) => findings(r, releases, NOW).map((f: { id: string }) => f.id);

describe("Para olhar", () => {
  it("fica vazio quando está tudo dentro do esperado", () => {
    expect(ids(report())).toEqual([]);
  });

  it("avisa da plataforma que tem instalador e nunca mandou nada", () => {
    const r = report({ platformsSeen: [{ platform: "windows", last_day: "2026-12-28" }] });
    expect(ids(r)).toEqual(["platform-android"]);
    // Sem as datas do GitHub, ou com o instalador recém-publicado, não dá para afirmar.
    expect(ids(r, null)).toEqual([]);
    expect(ids(r, [release("0.19.3", "2026-12-27", ["exe", "apk"])])).toEqual([]);
  });

  it("avisa quando uma plataforma ou tudo para de chegar", () => {
    expect(ids(report({ platformsSeen: [{ platform: "windows", last_day: "2026-12-10" }, { platform: "android", last_day: "2026-12-28" }] }))).toEqual(["platform-windows"]);
    expect(ids(report({ lastReceived: "2026-12-20T04:00:00Z" }))).toEqual(["silent"]);
    expect(ids(report({ lastReceived: null }))).toEqual(["silent"]);
  });

  it("queda conta a partir de duas e de 10% das aberturas", () => {
    const totals = (launches: number, unclean_exits: number) => report({ versionStats: [{ version: "0.19.3", launches, unclean_exits }] });
    expect(ids(totals(3, 1))).toEqual([]);
    expect(ids(totals(100, 9))).toEqual([]);
    expect(findings(totals(14, 6), RELEASES, NOW)[0].title).toBe("O app não tinha fechado direito em 6 de 14 aberturas");
    expect(findings(totals(43, 17), RELEASES, NOW)[0].title).toBe("O app não tinha fechado direito em 40% das aberturas (17 de 43)");
  });

  it("não faz alarme com versões que contavam atualizar como fechar errado", () => {
    expect(["0.14.2", "0.19.2", "0.19.3", "0.20.0", "0.21.0", "0.21.1", "0.22.2"].map(countsUpdates)).toEqual([true, true, false, true, true, false, false]);
    const old = { version: "0.20.0", launches: 8, unclean_exits: 6, days: [{ day: "2026-12-27", launches: 8 }] };
    expect(ids(report({ versionStats: [old] }))).toEqual([]);
    const [f] = findings(report({ versionStats: [old, { version: "0.19.3", launches: 5, unclean_exits: 2 }] }), RELEASES, NOW);
    expect(f.title).toBe("O app não tinha fechado direito em 2 de 5 aberturas");
    expect(f.detail).toBe("Na mais nova em uso, 0.19.3: 2 de 5. Sem contar 6 de versões antigas, em que a marca não prova uma queda.");
    // Num dia em que também abriu uma versão confiável, a marca vale.
    expect([...doubtfulDays(report({ versionStats: [old] }))]).toEqual(["2026-12-27"]);
    expect([...doubtfulDays(report({ versionStats: [old, { version: "0.19.3", launches: 1, days: [{ day: "2026-12-27", launches: 1 }] }] }))]).toEqual([]);
  });

  it("antes da 0.22.3, uma marca vinda do Android põe a versão em dúvida", () => {
    const exits = (platform: string) => [{ category: "crash", component: "app", code: "unclean_exit", platforms: [platform] }];
    const versionStats = [{ version: "0.22.1", launches: 5, unclean_exits: 3 }];
    expect(ids(report({ versionStats, topErrors: exits("windows") }))).toEqual(["unclean"]);
    expect(ids(report({ versionStats, topErrors: exits("android") }))).toEqual([]);
    expect(trustsUnclean({ topErrors: exits("android") })("0.22.3")).toBe(true);
  });

  it("mostra a fonte que falha pelo nome e deixa de fora a que quase não falha", () => {
    const source = (source: string, queries: number, errors: number) => ({ source, queries, opens: 0, chapters: 0, errors, installs: 1, last_day: "2026-12-19" });
    const r = report({ sources: [source(SOURCE, 13, 4), source("mangadex/pt-br", 200, 5), source("demo/x", 1, 1)] });
    const [f, ...rest] = findings(r, RELEASES, NOW);
    expect(f.title).toBe("mangalivre falhou em 4 de 13 pedidos");
    expect(rest).toEqual([]);
  });

  it("erros do app entram; os de fontes e a queda já têm o lugar deles", () => {
    const error = (category: string, component: string, code: string) => ({ category, component, code, http_status: 0, errors: 3, installs: 1, first_version: "0.18.3", last_version: "0.18.3" });
    const r = report({ topErrors: [error("source", "sources", "timeout"), error("crash", "app", "unclean_exit"), error("reader", "reader", "render_reader")] });
    expect(findings(r, RELEASES, NOW)).toEqual([{ id: "error-reader-render_reader-0", where: "falhas", title: "O leitor quebrou: 3 vezes", detail: "1 instalação, na 0.18.3." }]);
  });

  it("espera longa precisa de medições suficientes", () => {
    const perf = (metric: string, samples: number, avg_ms: number) => ({ metric, samples, avg_ms, max_ms: 109390 });
    expect(ids(report({ performance: [perf("explore_results", 4, 20000), perf("chapter_open", 50, 4900), perf("startup", 9, 2500)] }))).toEqual(["slow-startup"]);
    expect(findings(report({ performance: [perf("explore_results", 31, 11400)] }), RELEASES, NOW)[0].title).toBe("Explorar leva 11 s em média");
  });
});

describe("uma versão só", () => {
  it("usa as contagens exatas da versão e não repete os avisos gerais", () => {
    const r = report({
      platformsSeen: [],
      lastReceived: null,
      topErrors: [{ category: "crash", component: "app", code: "unclean_exit", by_day: { "2026-12-27": 1 } }],
    });
    const f = focus(r, "0.18.3");
    expect(f.totals).toMatchObject({ launches: 10, unclean_exits: 1 });
    expect(f.daily.map((d: { launches: number; unclean_exits: number }) => [d.launches, d.unclean_exits])).toEqual([[10, 1], [0, 0]]);
    expect(ids(f)).toEqual([]);
    expect(previousTotals(f)).toBeNull();
    expect(focus(r, "")).toBe(r);
  });
});

describe("textos e grupos", () => {
  it("nome da fonte, com o identificador só quando dois ficariam iguais", () => {
    expect(sourceName(SOURCE)).toEqual({ name: "mangalivre", lang: "pt" });
    expect(sourceName("eu.kanade.tachiyomi.extension.all.mangadex/1")).toEqual({ name: "mangadex", lang: "" });
    expect(sourceName("mangadex/pt-br")).toEqual({ name: "mangadex", lang: "pt-br" });
    expect(sourceLabels([SOURCE]).get(SOURCE).name).toBe("mangalivre");
    expect(sourceLabels([SOURCE, SOURCE.replace("2834", "9999")]).get(SOURCE).name).toBe("mangalivre 283488");
  });

  it("falha desconhecida aparece como veio", () => {
    expect(errorTitle({ component: "sources", code: "codigo_novo", http_status: 0 })).toBe("sources / codigo_novo");
    expect(errorTitle({ component: "series_open", code: "source_network", http_status: 503 })).toBe("O site da fonte não respondeu ao abrir uma obra (HTTP 503)");
  });

  it("tempo e proporção", () => {
    expect([duration(176), duration(3961), duration(21258)]).toEqual(["0,18 s", "4,0 s", "21 s"]);
    expect([share(3, 7), share(5, 20)]).toEqual(["3 de 7", "25% (5 de 20)"]);
  });

  it("agrupa os dias para caber, terminando sempre no último", () => {
    expect(bins("2026-12-01", "2026-12-30", 40).columns).toHaveLength(30);
    const weeks = bins("2026-07-02", "2026-12-28", 40);
    expect(weeks.size).toBe(7);
    expect(weeks.columns.at(-1)).toEqual({ from: "2026-12-22", to: "2026-12-28" });
    expect(weeks.columns[0].from).toBe("2026-07-02");
    expect(weeks.indexOf("2026-12-21")).toBe(weeks.columns.length - 2);
  });

  it("a última versão oficial entra na tabela mesmo sem ninguém nela", () => {
    const { rows, latest } = versionRows(report(), RELEASES);
    expect(latest).toBe("0.19.3");
    expect(rows.map((v: { version: string; launches: number }) => [v.version, v.launches])).toEqual([["0.19.3", 0], ["0.18.3", 10], ["0.14.2", 4]]);
  });

  it("período anterior só quando a telemetria já existia nele todo", () => {
    expect(previousTotals(report())).toMatchObject({ launches: 2 });
    expect(previousTotals(report({ since: "2026-12-26" }))).toBeNull();
  });

  it("o texto copiado traz as mesmas seções da tela", () => {
    const text = snapshot(report(), RELEASES, { now: NOW });
    for (const heading of ["## Para olhar", "## Versões", "## Fontes", "## Falhas", "## Dias com uso"]) expect(text).toContain(heading);
    expect(text).toContain("Nada fora do esperado.");
    expect(text).toContain("Última versão oficial: 0.19.3.");
    expect(text).toContain("| 0.18.3 | 2026-12-24 | 1 | 10 | 1 (pode não ser queda) | 0 |");
    expect(text).toContain("| 2026-12-27 | 1 | 10 | 1 (pode não ser queda) |");
  });

  it("sem o GitHub, o texto copiado não chama nenhuma versão de prévia", () => {
    const text = snapshot(report(), null, { now: NOW });
    expect(text).toContain("O GitHub não respondeu");
    expect(text).toContain("| 0.18.3 | não consultado |");
    expect(text).not.toMatch(/prévia|desconhecida/);
  });

  it("um dia com o app já aberto entra em Dias com uso", () => {
    const daily = [{ day: "2026-12-27", installs: 1, launches: 0, unclean_exits: 0 }, { day: "2026-12-28", installs: 0, launches: 0, unclean_exits: 0 }];
    const text = snapshot(report({ daily }), RELEASES, { now: NOW });
    expect(text).toContain("| 2026-12-27 | 1 | 0 | 0 |");
    expect(text).not.toContain("| 2026-12-28 | 0 |");
  });
});
