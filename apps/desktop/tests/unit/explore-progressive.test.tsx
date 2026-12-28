// O Explorar mostra cada obra assim que ela pode aparecer, guarda o lugar das que faltam e abre com a lista da última vez.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { App } from "../../src/app/App";
import type { SeriesCard, SourceSummary } from "@prancha/shared/domain/online";
import { EXPLORE_TTL_MS, ensure, prefetchExplore, resetExplore, retry, sectionOf, showMore, visibleSlots, type Search } from "../../src/features/online/explore-store";

const source = (id: string): SourceSummary => ({ extensionId: "ext", extensionName: "Extensão", repositoryName: "Repositório", sourceId: id, name: `Fonte ${id.toUpperCase()}`, language: "pt-BR", description: null, kinds: ["comic"], rating: "general", direction: "left-to-right", supportsLatest: true, supportsSearch: true });
const card = (id: number, sourceId = "a"): SeriesCard => ({ id, extensionId: "ext", sourceId, sourceName: null, remoteId: String(id), title: `Obra ${id}`, hasCover: false, summary: null, author: null, genres: [], status: null, language: "pt-BR", following: false, chapterSort: "desc", lastCheckedAt: null, lastUpdateAt: null, favorite: false, newCount: 0 });
const range = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, i) => from + i);
/** Uma página em que nenhuma obra foi conferida ainda, a não ser as de `known`. */
const page = (ids: number[], { known = [], hasMore = false }: { known?: number[]; hasMore?: boolean } = {}) => ({ results: known.map((id) => card(id)), hasMore, unverified: 0, order: ids, pending: ids.filter((id) => !known.includes(id)) });

const popular: Search = { mode: "popular", query: "", kind: "" };
const A = source("a");
const section = (search = popular) => sectionOf(search, A)!;
const ids = (search = popular) => section(search).results.map((item) => item.id);

let handlers: Record<string, (args: Record<string, unknown>) => unknown>;
let calls: Array<{ cmd: string; args: Record<string, unknown> }>;
let now = 1_000_000;
const count = (cmd: string) => calls.filter((c) => c.cmd === cmd).length;

beforeEach(() => {
  calls = [];
  now = 1_000_000;
  vi.spyOn(Date, "now").mockImplementation(() => now);
  handlers = {
    get_settings: () => ({ "plugins.online": true, onboarding: { status: "completed", step: 4, comicId: null } }),
    get_home: () => ({ total: 0, continueReading: [], recentlyAdded: [], favorites: [], recentlyOpened: [] }),
    list_comics: () => [],
    list_collections: () => [],
    updates_snapshot: () => ({ currentVersion: "0.2.0", available: null, declinedVersion: null, failedVersion: null, welcome: null, updatedAt: null, lastCheckAt: null, needsAdmin: false }),
    sources_list: () => [A],
    series_following: () => [],
    series_library: () => [],
    downloads_list: () => [],
    series_check: (args) => card(Number(args.id)),
    series_cards: (args) => (args.ids as number[]).map((id) => card(id)),
  };
  mockWindows("main");
  mockIPC(
    (cmd, args) => {
      calls.push({ cmd, args: (args ?? {}) as Record<string, unknown> });
      return handlers[cmd]?.((args ?? {}) as Record<string, unknown>) ?? null;
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
});

const settled = () => waitFor(() => expect(section()).toMatchObject({ status: "ready", loadingMore: false, refreshing: false }));

describe("Explorar aos poucos", () => {
  it("cada obra aparece ao passar na conferência, e as outras ficam com o lugar guardado", async () => {
    const release = new Map<number, (value: unknown) => void>();
    handlers.source_popular = () => page([1, 2, 3], { known: [2] });
    handlers.series_check = (args) => new Promise((resolve) => release.set(Number(args.id), resolve));
    render(<App />);
    await userEvent.click(await screen.findByRole("button", { name: "Explorar" }));
    const clear = screen.queryByRole("button", { name: "Limpar pesquisa" });
    if (clear) await userEvent.click(clear);
    await userEvent.click(await screen.findByRole("radio", { name: /Populares/ }));

    const region = await screen.findByRole("region", { name: "Fonte A" });
    expect(await within(region).findByRole("button", { name: /Obra 2/ })).toBeTruthy();
    expect(region.querySelectorAll("li[aria-hidden]")).toHaveLength(2);
    expect(within(region).queryByText("Nada encontrado.")).toBeNull();

    await act(async () => release.get(1)!(card(1)));
    expect(await within(region).findByRole("button", { name: /Obra 1/ })).toBeTruthy();
    // A que não pode aparecer some sem deixar rastro.
    await act(async () => release.get(3)!(null));
    await waitFor(() => expect(region.querySelectorAll("li[aria-hidden]")).toHaveLength(0));
    expect(within(region).getAllByRole("listitem").map((item) => item.textContent)).toEqual([expect.stringContaining("Obra 1"), expect.stringContaining("Obra 2")]);
  });

  it("confere só a leva da tela, e o resto quando a pessoa pede mais", async () => {
    handlers.source_popular = () => page(range(1, 24), { hasMore: true });
    ensure(popular, [A]);
    await settled();
    expect(ids()).toEqual(range(1, 10));
    expect(count("series_check")).toBe(10);
    expect(visibleSlots(section())).toHaveLength(10);

    showMore(popular, A);
    await settled();
    expect(ids()).toEqual(range(1, 20));
    expect([count("series_check"), count("source_popular")]).toEqual([20, 1]);
  });

  it("numa pesquisa, confere a página inteira", async () => {
    const search: Search = { ...popular, query: "obra" };
    handlers.source_search = () => page(range(1, 14));
    ensure(search, [A]);
    await waitFor(() => expect(ids(search)).toHaveLength(14));
  });

  it("completa a leva com a página seguinte quando obras não podem aparecer", async () => {
    handlers.source_popular = (args) => (args.page === 1 ? page(range(1, 10), { hasMore: true }) : page(range(11, 20)));
    handlers.series_check = (args) => (Number(args.id) % 2 ? null : card(Number(args.id)));
    ensure(popular, [A]);
    await settled();
    expect(ids()).toEqual([2, 4, 6, 8, 10, 12, 14, 16, 18, 20]);
  });

  it("falhas seguidas param a conferência, e um site que pede verificação oferece o caminho", async () => {
    handlers.source_popular = () => page(range(1, 24), { known: [1] });
    handlers.series_check = () => {
      throw { code: "source_error", message: "Fora do ar." };
    };
    ensure(popular, [A]);
    await settled();
    expect(count("series_check")).toBeLessThan(10);
    expect(section()).toMatchObject({ unverified: 23, items: [{ id: 1 }] });

    handlers.series_check = () => {
      throw { code: "source_protected", message: "Verifique." };
    };
    handlers.source_popular = () => page([7, 8]);
    resetExplore();
    ensure(popular, [A]);
    await waitFor(() => expect(section()).toMatchObject({ status: "failed", protected: true, error: "Verifique." }));
  });

  it("sair no meio cancela a conferência, e a volta continua de onde parou", async () => {
    handlers.source_popular = () => page(range(1, 10));
    let answer = 3;
    handlers.series_check = (args) => (answer-- > 0 ? card(Number(args.id)) : new Promise(() => undefined));
    ensure(popular, [A]);
    await waitFor(() => expect(ids()).toHaveLength(3));
    ensure({ ...popular, mode: "latest" }, []);
    expect(section().loadingMore).toBe(false);
    expect(count("source_cancel")).toBeGreaterThan(0);

    handlers.series_check = (args) => card(Number(args.id));
    ensure(popular, [A]);
    await settled();
    expect(ids()).toEqual(range(1, 10));
    expect(count("source_popular")).toBe(1);
  });
});

describe("a lista da última vez", () => {
  const visit = async () => {
    handlers.source_popular = () => page([1, 2]);
    ensure(popular, [A]);
    await settled();
    // O app fechou e abriu de novo.
    resetExplore({ keepSaved: true });
    calls = [];
  };

  it("aparece na hora, sem consultar a fonte enquanto vale", async () => {
    await visit();
    ensure(popular, [A]);
    await settled();
    expect(ids()).toEqual([1, 2]);
    expect(count("source_popular")).toBe(0);
  });

  it("vencida, aparece na hora e é atualizada em segundo plano", async () => {
    await visit();
    now += EXPLORE_TTL_MS + 1;
    let answer!: (value: unknown) => void;
    handlers.source_popular = () => new Promise((resolve) => (answer = resolve));
    ensure(popular, [A]);
    await waitFor(() => expect(section()).toMatchObject({ status: "ready", refreshing: true }));
    expect(ids()).toEqual([1, 2]);
    await waitFor(() => expect(answer).toBeTruthy());
    answer(page([3, 1], { known: [1] }));
    await settled();
    expect(ids()).toEqual([3, 1]);
  });

  it("obras que não existem mais, ou de outra fonte, não voltam", async () => {
    await visit();
    handlers.series_cards = () => [card(1, "b")];
    ensure(popular, [A]);
    await settled();
    expect([ids(), count("source_popular")]).toEqual([[1, 2], 1]);
  });

  it("é atualizada depois de o app abrir, só para quem usa o Explorar", async () => {
    await prefetchExplore();
    expect(count("sources_list")).toBe(0);
    await visit();
    now += EXPLORE_TTL_MS + 1;
    handlers.sources_list = () => [A, source("nunca-aberta")];
    await prefetchExplore();
    await settled();
    expect(calls.filter((c) => c.cmd === "source_popular").map((c) => c.args.sourceId)).toEqual(["a"]);
  });
});

it("uma fonte lenta deixa a vez na fila para as outras", async () => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  try {
    const sources = range(1, 6).map((id) => source(String(id)));
    handlers.source_popular = (args) => (args.sourceId === "6" ? page([]) : new Promise(() => undefined));
    ensure(popular, sources);
    await vi.advanceTimersByTimeAsync(1000);
    expect(count("source_popular")).toBe(5);
    await vi.advanceTimersByTimeAsync(8000);
    expect(sectionOf(popular, sources[5]!)?.status).toBe("ready");
  } finally {
    vi.useRealTimers();
  }
});

it("tentar de novo não espera a consulta anterior", async () => {
  handlers.source_popular = () => new Promise(() => undefined);
  ensure(popular, [A]);
  await waitFor(() => expect(count("source_popular")).toBe(1));
  handlers.source_popular = () => page([5]);
  retry(popular, A);
  await settled();
  expect(ids()).toEqual([5]);
});
