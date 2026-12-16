import { describe, expect, it } from "vitest";
import { parseLibrarySearch } from "../../src/domain/library-search";
import { buildQuery, MAX_SAVED_LISTS, nextTri, NO_FILTERS, rememberFilters, sanitizeLibraryFilters, type SavedFilters } from "../../src/domain/library-filters";
import { sanitizeSettings } from "../../src/domain/settings";

describe("pesquisa da biblioteca com campos", () => {
  const cases: Array<[string, Partial<ReturnType<typeof parseLibrarySearch>>]> = [
    ["", {}],
    ["batman ano um", { words: ["batman", "ano", "um"] }],
    ['"ano um" batman', { words: ["ano um", "batman"] }],
    ['"sem fim', { words: ["sem fim"] }],
    ["-spoiler naruto", { words: ["naruto"], excludedWords: ["spoiler"] }],
    ["spider-man", { words: ["spider-man"] }],
    ["- solto", { words: ["-", "solto"] }],
    ["autor:kenji", { fields: [{ field: "writer", value: "kenji", exclude: false }] }],
    ['Autor:"Kenji Autor"', { fields: [{ field: "writer", value: "Kenji Autor", exclude: false }] }],
    ["série:legal editora:lua", { fields: [{ field: "series", value: "legal", exclude: false }, { field: "publisher", value: "lua", exclude: false }] }],
    ['-tag:"slice of life" tags:acao', { fields: [{ field: "tag", value: "slice of life", exclude: true }, { field: "tag", value: "acao", exclude: false }] }],
    ["gênero:terror", { fields: [{ field: "tag", value: "terror", exclude: false }] }],
    ["autor:", {}],
    ["estado:lendo", { statuses: ["reading"] }],
    ["status:não-lido -estado:concluído", { statuses: ["unread"], excludeStatuses: ["completed"] }],
    ['estado:"em andamento" estado:lendo', { statuses: ["reading"] }],
    // Campo desconhecido e estado que não existe viram texto livre.
    ["re:zero", { words: ["re:zero"] }],
    ["-volume:2", { excludedWords: ["volume:2"] }],
    ["estado:pausado", { words: ["estado:pausado"] }],
    ["batman: ano", { words: ["batman:", "ano"] }],
  ];
  it.each(cases)("%s", (text, expected) => {
    expect(parseLibrarySearch(text)).toEqual({ words: [], excludedWords: [], fields: [], statuses: [], excludeStatuses: [], ...expected });
  });
});

describe("filtros de três estados", () => {
  const none = parseLibrarySearch("");

  it("alterna ignorar, incluir e excluir", () => {
    expect(nextTri(undefined)).toBe("include");
    expect(nextTri("include")).toBe("exclude");
    expect(nextTri("exclude")).toBeNull();
  });

  it("monta a consulta com inclusões e exclusões", () => {
    const query = buildQuery({}, { statuses: { reading: "include", completed: "exclude" }, favorites: "exclude", formats: { pdf: "exclude", cbz: "include" } }, parseLibrarySearch("x -y autor:a"));
    expect(query).toMatchObject({
      words: ["x"],
      excludedWords: ["y"],
      fields: [{ field: "writer", value: "a", exclude: false }],
      statuses: ["reading"],
      excludeStatuses: ["completed"],
      favoritesOnly: undefined,
      excludeFavorites: true,
      formats: ["cbz"],
      excludeFormats: ["pdf"],
    });
    expect(query.text).toBeUndefined();
    expect(buildQuery({}, NO_FILTERS, none)).toMatchObject({ statuses: undefined, excludeStatuses: undefined, formats: undefined, excludeFavorites: undefined });
  });

  it("estado da pesquisa soma aos chips e respeita a lista", () => {
    expect(buildQuery({}, { ...NO_FILTERS, statuses: { unread: "include" } }, parseLibrarySearch("estado:lido")).statuses).toEqual(["unread", "completed"]);
    // Continuar lendo só tem "em andamento": pedir outro estado deixa a lista vazia.
    const reading = buildQuery({ statuses: ["reading"] }, NO_FILTERS, parseLibrarySearch("estado:lido"));
    expect(reading.statuses).toBeUndefined();
    expect(reading.excludeStatuses).toEqual(["unread", "reading", "completed"]);
    expect(buildQuery({ statuses: ["reading"] }, NO_FILTERS, none).statuses).toEqual(["reading"]);
    expect(buildQuery({ favoritesOnly: true }, NO_FILTERS, none).favoritesOnly).toBe(true);
  });

  it("valida o que vem das configurações", () => {
    expect(sanitizeLibraryFilters(null)).toEqual({});
    expect(sanitizeLibraryFilters([1])).toEqual({});
    expect(
      sanitizeLibraryFilters({
        library: { statuses: { reading: "include", bogus: "include", unread: "talvez" }, favorites: "exclude", formats: { pdf: "exclude" }, sort: "added", desc: true },
        "collection:3": { statuses: 1, favorites: "sim", formats: null, sort: "aleatorio", desc: "não" },
        quebrado: 5,
      }),
    ).toEqual({
      library: { statuses: { reading: "include" }, favorites: "exclude", formats: { pdf: "exclude" }, sort: "added", desc: true },
      "collection:3": { statuses: {}, favorites: null, formats: {} },
    });
    expect(sanitizeSettings({ "library.filters": "lixo" })["library.filters"]).toEqual({});
  });

  it("lembra as últimas listas e esquece a que ficou sem filtro", () => {
    const f = (n: number): SavedFilters => ({ ...NO_FILTERS, formats: { pdf: n % 2 ? "include" : "exclude" } });
    let all: Record<string, SavedFilters> = {};
    for (let i = 0; i < MAX_SAVED_LISTS + 5; i++) all = rememberFilters(all, `collection:${i}`, f(i));
    expect(Object.keys(all)).toHaveLength(MAX_SAVED_LISTS);
    expect(all["collection:0"]).toBeUndefined();
    all = rememberFilters(all, "collection:10", f(1));
    expect(Object.keys(all).at(-1)).toBe("collection:10");
    all = rememberFilters(all, "collection:10", { ...NO_FILTERS });
    expect(all["collection:10"]).toBeUndefined();
    // A ordenação sozinha também é lembrada.
    expect(rememberFilters({}, "recent", { ...NO_FILTERS, sort: "title" })).toEqual({ recent: { ...NO_FILTERS, sort: "title" } });
  });
});
