import { describe, expect, it } from "vitest";
import {
  buildRecap,
  defaultRecapYear,
  firstDay,
  formatAmount,
  formatDuration,
  formatRange,
  isRecapSeason,
  profileProof,
  recapYears,
  wholeDays,
  type RecapHistory,
  type RecapReading,
  type RecapWork,
} from "@prancha/shared/domain/recap";

const BRT = -180;
const MIN = 60_000;
const HOUR = 60 * MIN;
/** Horário de Brasília. */
const at = (year: number, month: number, day: number, hour = 12, minute = 0) => Date.UTC(year, month - 1, day, hour + 3, minute);

function book(...titles: Array<string | Partial<RecapWork>>) {
  const history: RecapHistory = { works: titles.map((entry) => ({ kind: "series", title: "Obra", author: null, genres: [], seriesId: 1, ended: false, unread: 1, ...(typeof entry === "string" ? { title: entry } : entry) })), items: [], readings: [] };
  const keys = new Map<string, number>();
  /** Lê um capítulo. `minutes` nulo é uma leitura de antes de o tempo ser medido. */
  const read = (work: number, chapter: number, start: number, minutes: number | null = 10, extra: { finished?: boolean; offset?: number | null; pages?: number } = {}) => {
    const key = `${work}:${chapter}`;
    if (!keys.has(key)) {
      keys.set(key, history.items.length);
      history.items.push({ title: `Capítulo ${chapter}`, number: String(chapter), local: null });
    }
    const reading: RecapReading = [work, keys.get(key)!, start, start + (minutes ?? 10) * MIN, minutes === null ? null : minutes * MIN, minutes === null ? null : (extra.pages ?? 20), extra.finished ?? true, extra.offset === undefined ? BRT : extra.offset];
    history.readings.push(reading);
    history.readings.sort((a, b) => a[2] - b[2]);
  };
  return { history, read };
}

const DEC_31 = at(2027, 12, 31, 23);

describe("Recap do ano", () => {
  it("só há Recap com capítulos suficientes, e em janeiro abre o do ano que acabou", () => {
    const { history, read } = book("A");
    for (let i = 0; i < 5; i++) read(0, i, at(2026, 11, 10 + i), null);
    for (let i = 0; i < 4; i++) read(0, 10 + i, at(2027, 1, 1 + i));
    expect(recapYears(history)).toEqual([2026]);
    read(0, 20, at(2027, 1, 9));
    expect(recapYears(history)).toEqual([2027, 2026]);
    expect(defaultRecapYear([2027, 2026], new Date(2027, 0, 1).getTime())).toBe(2026);
    expect(defaultRecapYear([2027, 2026], new Date(2027, 2, 1).getTime())).toBe(2027);
    expect(defaultRecapYear([2027], new Date(2027, 0, 9).getTime())).toBe(2027);
    expect(defaultRecapYear([], DEC_31)).toBeNull();
    expect([isRecapSeason(new Date(2026, 11, 1).getTime()), isRecapSeason(new Date(2027, 0, 31).getTime()), isRecapSeason(new Date(2027, 1, 1).getTime())]).toEqual([true, true, false]);
  });

  it("sem tempo medido, conta capítulos e não inventa horas, páginas nem primeira leitura", () => {
    const { history, read } = book("A", "B");
    for (let i = 0; i < 12; i++) read(i % 3 ? 0 : 1, i, at(2026, 11, 9 + i, 21), null);
    const recap = buildRecap(history, 2026, at(2027, 1, 1));
    expect(recap).toMatchObject({ timed: false, total: 12, chapters: 12, pages: null, edges: null, months: null, whole: false, works: [0, 1], weights: [8, 4] });
    expect(formatRange(recap.from, recap.to)).toBe("9 de novembro a 31 de dezembro");
    expect(formatAmount(recap, recap.weights[0]!)).toBe("8 capítulos");
    expect(recap.hour?.top).toBe(21);
  });

  it("soma tempo e páginas, e o capítulo relido conta uma vez", () => {
    const { history, read } = book("A", "B");
    read(0, 1, at(2027, 1, 2), 30);
    read(0, 1, at(2027, 1, 2, 13), 30);
    read(1, 1, at(2027, 2, 2), 45);
    read(1, 2, at(2027, 3, 2), 0.2, { finished: false });
    const recap = buildRecap(history, 2027, DEC_31);
    expect(recap).toMatchObject({ timed: true, total: 105 * MIN, chapters: 2, pages: 60, days: 2, works: [0, 1], whole: true });
    expect(recap.returns).toEqual([]);
  });

  it("o dia e a hora são os de quem leu", () => {
    const { history, read } = book("A");
    read(0, 90, at(2026, 12, 20));
    for (let i = 0; i < 12; i++) read(0, i, at(2027, 5, 1 + i, 23, 30));
    // 23h30 de 31 de dezembro em Brasília já é 2028 em UTC.
    read(0, 50, at(2027, 12, 31, 23, 30));
    const recap = buildRecap(history, 2027, at(2028, 1, 5));
    expect(recap.hour?.top).toBe(23);
    expect(recap.edges).toMatchObject({ first: { day: firstDay(2027) + 120, minutes: 23 * 60 + 30 }, last: { day: firstDay(2028) - 1 } });
    expect(recap.streak).toMatchObject({ days: 12 });
  });

  it("maratona: capítulos diferentes sem uma pausa longa", () => {
    const { history, read } = book("A", "B");
    for (let i = 0; i < 8; i++) read(i < 6 ? 0 : 1, i, at(2027, 7, 17, 20, i * 15));
    read(0, 1, at(2027, 7, 17, 22, 5));
    for (let i = 20; i < 26; i++) read(0, i, at(2027, 8, i, 20));
    history.items[2]!.local = { id: 7, coverRev: 1, pages: 30 };
    const { marathon } = buildRecap(history, 2027, DEC_31);
    expect(marathon).toMatchObject({ chapters: 8, work: 0, otherWorks: 1, day: firstDay(2027) + 197, ms: 90 * MIN });
    expect(marathon!.pages).toHaveLength(6);
    expect(marathon!.pages.every(({ comic, page }) => comic === 7 && page > 0 && page < 29)).toBe(true);
  });

  it("releu, voltou e parou", () => {
    const { history, read } = book("Relida", "Retomada", "Parada", { title: "Terminada", unread: 0 });
    for (let i = 0; i < 4; i++) {
      read(0, i, at(2026, 12, 1 + i));
      read(0, i, at(2027, 6, 1 + i));
      read(2, i + 1, at(2027, 2, 1 + i));
      read(3, i + 1, at(2027, 1, 1 + i));
    }
    read(1, 1, at(2027, 1, 10));
    read(1, 2, at(2027, 6, 2));
    expect(buildRecap(history, 2027, DEC_31).returns).toEqual([
      { kind: "reread", work: 0, chapters: 4 },
      { kind: "back", work: 1, days: 143 },
      { kind: "stopped", work: 2, number: "4" },
    ]);
  });

  it("gêneros somam 100 e escondem formato e conteúdo adulto", () => {
    const tag = (...keys: string[]) => keys.map((key) => ({ key, name: key }));
    const { history, read } = book({ genres: tag("acao", "long strip", "drama") }, { genres: tag("acao", "adulto", "isekai", "tema raro") });
    for (let i = 0; i < 6; i++) read(i % 2, i, at(2027, 3, 1 + i));
    const { genres } = buildRecap(history, 2027, DEC_31);
    expect(genres!.map((genre) => genre.label)).toEqual(["Ação", "Drama", "Isekai", "tema raro"]);
    expect(genres!.reduce((total, genre) => total + genre.share, 0)).toBe(100);
  });

  it("autor do ano só com outros para comparar", () => {
    const { history, read } = book({ author: "PTJ, Outra pessoa" }, { author: "ptj" }, { author: "B" }, { author: "Unknown" });
    for (let i = 0; i < 9; i++) read(i % 4, i, at(2027, 3, 1 + i));
    expect(buildRecap(history, 2027, DEC_31).author).toBeNull();
    history.works[3]!.author = "C";
    expect(buildRecap(history, 2027, DEC_31).author).toMatchObject({ name: "PTJ", works: [0, 1], chapters: 5, others: [{ name: "B", chapters: 2 }, { name: "C", chapters: 2 }] });
  });

  describe("perfis", () => {
    const profile = (setup: (read: ReturnType<typeof book>["read"], history: RecapHistory) => void, works = 6) => {
      const { history, read } = book(...Array.from({ length: works }, (_, i) => `Obra ${i}`));
      setup(read, history);
      const recap = buildRecap(history, 2027, DEC_31);
      return { id: recap.profile.id, proof: profileProof(recap) };
    };
    /** Terças às 15 h, obras alternadas: nenhum padrão. */
    const plain = (read: ReturnType<typeof book>["read"], n: number, hour = 15, from = 0) => {
      for (let i = 0; i < n; i++) read(i % 6, from + i, at(2027, 1, 5 + i * 7, hour), 60);
    };
    it.each([
      ["livre", "Sem hora, gênero ou ritmo fixo", (read) => plain(read, 40)],
      ["coruja", "40 das suas 60 horas foram entre 22 h e 4 h", (read) => (plain(read, 20), plain(read, 40, 23, 50))],
      ["madrugador", "30 das suas 50 horas foram entre 4 h e 8 h", (read) => (plain(read, 20), plain(read, 30, 5, 50))],
      ["constante", "Você leu em 300 de 365 dias", (read) => { for (let i = 0; i < 300; i++) read(i % 6, i, at(2027, 1, 1 + i, 15)); }],
      ["fds", "40 das suas 50 horas foram no fim de semana", (read) => { plain(read, 10); for (let i = 0; i < 40; i++) read(i % 6, 50 + i, at(2027, 1, 2 + i * 7, 15), 60); }],
      ["maratonista", "Em 4 dias você leu 15 ou mais capítulos", (read) => { for (let d = 0; d < 4; d++) for (let i = 0; i < 18; i++) read(d, i, at(2027, 2, 2 + d * 14, 12, i * 12)); }],
      ["nostalgico", "Você releu 12 capítulos", (read) => { plain(read, 36); for (let i = 0; i < 12; i++) read(i % 6, i, at(2027, 11, 2 + i, 15), 30); }],
      ["colecionador", "4 obras chegaram ao fim", (read, history) => { plain(read, 36); for (const work of history.works.slice(0, 4)) Object.assign(work, { ended: true, unread: 0 }); }],
      ["especialista", "36 das suas 36 horas foram em obras de ação", (read, history) => { plain(read, 36); for (const work of history.works) work.genres = [{ key: "acao", name: "Action" }]; }],
      ["fiel", "36 das suas 40 horas foram em duas obras", (read) => { for (let i = 0; i < 40; i++) read(i < 36 ? i % 2 : 2, i, at(2027, 1, 5 + i * 7, 15), 60); }],
    ] satisfies Array<[string, string, (read: ReturnType<typeof book>["read"], history: RecapHistory) => unknown]>)("%s", (id, proof, setup) => {
      expect(profile(setup)).toEqual({ id, proof });
    });
    it("explorador", () => {
      expect(profile((read) => { for (let i = 0; i < 40; i++) read(i % 20, i, at(2027, 1, 5 + i * 7, 15)); }, 20)).toEqual({ id: "explorador", proof: "Você leu 20 obras" });
    });
  });

  it("os textos não arredondam a favor", () => {
    expect([wholeDays(214 * HOUR), wholeDays(50 * HOUR), wholeDays(30 * HOUR), wholeDays(23 * HOUR)]).toEqual(["São quase 9 dias inteiros", "São mais de 2 dias inteiros", "É mais de um dia inteiro", null]);
    expect([formatDuration(372 * MIN), formatDuration(60 * MIN), formatDuration(1)]).toEqual(["6 horas e 12 minutos", "1 hora", "1 minuto"]);
    expect(formatRange(firstDay(2027), firstDay(2027) + 4)).toBe("1º a 5 de janeiro");
  });
});
