// As contas do Recap do ano, feitas no aparelho com o histórico de leitura (crates/prancha-core/src/recap.rs).
// Regras puras, com o instante sempre dado por quem chama (packages/shared/tests/recap.test.ts). Uma tela sem dado
// suficiente fica `null` e não aparece: o Recap nunca mostra um número que o histórico não sustenta.

/** Uma HQ que ainda está na biblioteca. */
export interface RecapLocal {
  id: number;
  coverRev: number | null;
  pages: number;
}

export interface RecapWork {
  kind: "series" | "comic";
  title: string;
  author: string | null;
  genres: Array<{ key: string; name: string }>;
  seriesId: number | null;
  ended: boolean;
  unread: number | null;
}

export interface RecapItem {
  title: string;
  number: string | null;
  local: RecapLocal | null;
}

/** Obra, item, início, fim, tempo lendo, páginas, chegou ao fim, fuso. */
export type RecapReading = [work: number, item: number, startedAt: number, endedAt: number, activeMs: number | null, pages: number | null, finished: boolean, utcOffset: number | null];

/** Da leitura mais antiga para a mais nova. */
export interface RecapHistory {
  works: RecapWork[];
  items: RecapItem[];
  readings: RecapReading[];
}

export const PROFILES = ["coruja", "madrugador", "maratonista", "constante", "fds", "explorador", "fiel", "nostalgico", "colecionador", "especialista", "livre"] as const;
export type ProfileId = (typeof PROFILES)[number];

/** `value` de `total`, na medida do Recap (`timed`) ou em dias, obras e capítulos, conforme o perfil. */
export interface RecapProfile {
  id: ProfileId;
  value: number;
  total: number;
  genre?: string;
}

/** Dias contados desde 1970, no fuso de quem leu. */
export type Day = number;

export interface Recap {
  year: number;
  /** O período que os números cobrem: o histórico pode ter começado no meio do ano, e o ano pode não ter acabado. */
  from: Day;
  to: Day;
  /** O ano inteiro, do primeiro ao último dia. */
  whole: boolean;
  /** As medidas são em tempo (ms). Sem tempo registrado, são em capítulos lidos. */
  timed: boolean;
  total: number;
  chapters: number;
  /** Só HQs, sem capítulos de fontes. */
  comicsOnly: boolean;
  pages: number | null;
  days: number;
  /** Obras lidas, da mais para a menos lida (posições em `RecapHistory.works`). */
  works: number[];
  weights: number[];
  chaptersOf: Map<number, number>;
  months: { first: number; values: number[]; works: Array<number | null>; top: number } | null;
  top: number | null;
  author: { name: string; works: number[]; chapters: number; others: Array<{ name: string; chapters: number }> } | null;
  genres: Array<{ key: string; label: string; share: number; work: number }> | null;
  hour: { values: number[]; top: number; weekday: number; weekdayValue: number } | null;
  marathon: { chapters: number; work: number; otherWorks: number; day: Day; ms: number | null; pages: Array<{ comic: number; page: number }> } | null;
  streak: { days: number; from: Day; to: Day } | null;
  /** Dias com leitura no período. */
  readDays: Set<Day>;
  returns: Array<{ kind: "reread"; work: number; chapters: number } | { kind: "back"; work: number; days: number } | { kind: "stopped"; work: number; number: string }>;
  edges: { first: RecapMoment; last: RecapMoment } | null;
  profile: RecapProfile;
}

export interface RecapMoment {
  day: Day;
  minutes: number;
  work: number;
  item: number;
}

const DAY_MS = 86_400_000;
const HOUR_MS = 3_600_000;
const MINUTE_MS = 60_000;
/** Abaixo disso não há ano para contar. */
export const MIN_CHAPTERS = 5;
/** Abrir e passar os olhos não é ler. */
const GLANCE_MS = 30_000;
/** Terminar de novo depois disso é reler. Antes, é a mesma leitura que passou pelo fim duas vezes. */
const REREAD_MS = 6 * HOUR_MS;
/** Pausa que encerra uma maratona. */
const BREAK_MS = 45 * MINUTE_MS;
/** Parte das leituras que precisa ter tempo medido para o Recap falar em horas. */
const TIMED_SHARE = 0.8;

const GENRE_LABELS: Record<string, string> = {
  acao: "Ação",
  animais: "Animais",
  apocalipse: "Apocalipse",
  "artes marciais": "Artes marciais",
  "artes marciais wuxia": "Wuxia",
  aventura: "Aventura",
  comedia: "Comédia",
  crime: "Crime",
  culinaria: "Culinária",
  demonios: "Demônios",
  drama: "Drama",
  esportes: "Esportes",
  fantasia: "Fantasia",
  "ficcao cientifica": "Ficção científica",
  filosofico: "Filosófico",
  "garotos magicos": "Garotas mágicas",
  harem: "Harém",
  "harem reverso": "Harém reverso",
  historico: "Histórico",
  horror: "Terror",
  isekai: "Isekai",
  jogos: "Jogos",
  magia: "Magia",
  medico: "Médico",
  militar: "Militar",
  misterio: "Mistério",
  monstros: "Monstros",
  musica: "Música",
  psicologico: "Psicológico",
  reencarnacao: "Reencarnação",
  romance: "Romance",
  samurai: "Samurai",
  "slice of life": "Cotidiano",
  sobrenatural: "Sobrenatural",
  sobrevivencia: "Sobrevivência",
  superpoderes: "Superpoderes",
  suspense: "Suspense",
  terror: "Terror",
  tragedia: "Tragédia",
  vampiros: "Vampiros",
  "viagem no tempo": "Viagem no tempo",
  "vida escolar": "Vida escolar",
  vilania: "Vilã",
  vinganca: "Vingança",
  zumbis: "Zumbis",
  "boys love": "Boys love",
  "girls love": "Girls love",
};
/** Formato da obra, e o que ninguém pediu para ver numa imagem feita para compartilhar. */
const HIDDEN_GENRES = new Set(["long strip", "adulto"]);
const NO_AUTHOR = /^(unknown|desconhecid[oa]|n\/?a|various|vários|-|\?)$/i;

const offsetOf = (at: number, offset: number | null) => offset ?? -new Date(at).getTimezoneOffset();
const localMs = (at: number, offset: number | null) => at + offsetOf(at, offset) * MINUTE_MS;
export const dayOf = (at: number, offset: number | null = null): Day => Math.floor(localMs(at, offset) / DAY_MS);
const dateOf = (day: Day) => new Date(day * DAY_MS);
export const yearOfDay = (day: Day) => dateOf(day).getUTCFullYear();
export const monthOfDay = (day: Day) => dateOf(day).getUTCMonth();
export const dateOfDay = (day: Day) => dateOf(day).getUTCDate();
/** 0 = domingo. */
export const weekdayOfDay = (day: Day) => dateOf(day).getUTCDay();
export const firstDay = (year: number): Day => Date.UTC(year, 0, 1) / DAY_MS;
export const daysInMonth = (year: number, month: number) => new Date(Date.UTC(year, month + 1, 0)).getUTCDate();

const sum = (values: Iterable<number>) => {
  let total = 0;
  for (const value of values) total += value;
  return total;
};
const add = <K>(map: Map<K, number>, key: K, value: number) => void map.set(key, (map.get(key) ?? 0) + value);
const ranked = <K>(map: Map<K, number>) => [...map].sort((a, b) => b[1] - a[1]);
const topIndex = (values: number[]) => values.reduce((best, value, i) => (value > values[best]! ? i : best), 0);

const counts = ([, , start, end, ms, , finished]: RecapReading) => finished || (ms ?? end - start) >= GLANCE_MS;

/** Os anos que já têm um Recap, do mais novo para o mais antigo. */
export function recapYears(history: RecapHistory): number[] {
  const read = new Map<number, Set<number>>();
  for (const [, item, start, , , , finished, offset] of history.readings) {
    if (!finished) continue;
    const year = yearOfDay(dayOf(start, offset));
    read.set(year, (read.get(year) ?? new Set()).add(item));
  }
  return [...read].filter(([, items]) => items.size >= MIN_CHAPTERS).map(([year]) => year).sort((a, b) => b - a);
}

/** O ano que abre primeiro: até fevereiro, ainda é o que acabou de terminar. */
export function defaultRecapYear(years: number[], now: number): number | null {
  const today = new Date(now);
  const current = today.getFullYear();
  if (today.getMonth() < 2 && years.includes(current - 1)) return current - 1;
  return years.find((year) => year <= current) ?? null;
}

/** Dezembro e janeiro, quando o Início chama para o Recap. */
export const isRecapSeason = (now: number) => [11, 0].includes(new Date(now).getMonth());

export function buildRecap(history: RecapHistory, year: number, now: number): Recap {
  const { works } = history;
  const readings = history.readings.filter(counts);
  const inYear = readings.filter(([, , start, , , , , offset]) => yearOfDay(dayOf(start, offset)) === year);
  const jan1 = firstDay(year);
  const today = dayOf(now);
  const begin = readings[0] ? dayOf(readings[0][2], readings[0][7]) : jan1;
  // Uma semana de folga: começar o ano sem ler não faz o histórico ser parcial.
  const from = begin > jan1 + 7 ? begin : jan1;
  const to = Math.min(today, firstDay(year + 1) - 1);
  const timed = inYear.length > 0 && inYear.filter((reading) => reading[4] !== null).length / inYear.length >= TIMED_SHARE;

  // A primeira vez que cada capítulo terminou no ano é o que conta como capítulo lido.
  const finishedItems = new Set<number>();
  const firstFinish = inYear.map(([, item, , , , , finished]) => finished && !finishedItems.has(item) && Boolean(finishedItems.add(item)));
  const weightAt = (i: number) => (timed ? (inYear[i]![4] ?? 0) : firstFinish[i] ? 1 : 0);

  const workWeight = new Map<number, number>();
  const chaptersOf = new Map<number, number>();
  const hours = Array<number>(24).fill(0);
  const weekdays = Array<number>(7).fill(0);
  const months = Array.from({ length: 12 }, () => new Map<number, number>());
  const readDays = new Set<Day>();
  const perDay = new Map<Day, number>();
  const perHourBand = { night: 0, dawn: 0 };
  inYear.forEach(([work, , start, , , , , offset], i) => {
    const day = dayOf(start, offset);
    const hour = Math.floor((localMs(start, offset) - day * DAY_MS) / HOUR_MS);
    const weight = weightAt(i);
    readDays.add(day);
    add(workWeight, work, weight);
    if (firstFinish[i]) {
      add(chaptersOf, work, 1);
      add(perDay, day, 1);
    }
    hours[hour]! += weight;
    weekdays[weekdayOfDay(day)]! += weight;
    add(months[monthOfDay(day)]!, work, weight);
    if (hour >= 22 || hour < 4) perHourBand.night += weight;
    else if (hour < 8) perHourBand.dawn += weight;
  });
  const order = ranked(workWeight);
  const ranking = order.map(([work]) => work);
  const total = sum(workWeight.values());
  const chapters = finishedItems.size;
  const genreWeight = new Map<string, number>();
  const genreReach = new Map<string, number>();
  const genreName = new Map<string, string>();
  for (const [work, weight] of order) {
    const genres = works[work]!.genres.filter((genre) => !HIDDEN_GENRES.has(genre.key));
    for (const { key, name } of genres) {
      add(genreWeight, key, weight / genres.length);
      add(genreReach, key, weight);
      if (!genreName.has(key)) genreName.set(key, GENRE_LABELS[key] ?? name);
    }
  }

  const rereads = findRereads(readings, year);
  const pagesRead = timed ? sum(inYear.map((reading) => reading[5] ?? 0)) : 0;
  const streak = longestStreak(readDays);
  const enough = chapters >= 10;

  return {
    year,
    from,
    to,
    whole: from === jan1 && to === firstDay(year + 1) - 1,
    timed,
    total,
    chapters,
    comicsOnly: ranking.every((work) => works[work]!.kind === "comic"),
    pages: pagesRead > 0 ? pagesRead : null,
    days: readDays.size,
    works: ranking,
    weights: order.map(([, weight]) => weight),
    chaptersOf,
    months: monthScene(months, year, from, to),
    top: ranking[0] !== undefined && (chaptersOf.get(ranking[0]) ?? 0) >= 3 ? ranking[0] : null,
    author: authorScene(history, ranking, chaptersOf),
    genres: genreScene(genreWeight, genreName, works, ranking),
    hour: enough && total > 0 ? { values: hours, top: topIndex(hours), weekday: topIndex(weekdays), weekdayValue: Math.max(...weekdays) } : null,
    marathon: findMarathon(history, inYear),
    streak: streak && streak.days >= 3 ? streak : null,
    readDays,
    returns: findReturns(history, readings, rereads, year, now),
    edges: from === jan1 && inYear.length > 1 && dayOf(inYear[0]![2], inYear[0]![7]) !== dayOf(inYear.at(-1)![2], inYear.at(-1)![7]) ? { first: moment(inYear[0]!), last: moment(inYear.at(-1)!) } : null,
    profile: enough ? pickProfile() : { id: "livre", value: 0, total: 0 },
  };

  /** O perfil que mais se destaca. Os limites são fixos: ninguém é comparado com ninguém. */
  function pickProfile(): RecapProfile {
    const span = to - from + 1;
    const found: Array<{ score: number; profile: RecapProfile }> = [];
    const propose = (id: ProfileId, value: number, of: number, threshold: number, allowed = true, genre?: string) => {
      const score = of > 0 ? value / of / threshold : 0;
      if (allowed && score >= 1) found.push({ score: Math.min(score, 2), profile: { id, value, total: of, genre } });
    };
    const binges = [...perDay.values()].filter((count) => count >= 15).length;
    const known = ranking.filter((work) => works[work]!.unread !== null);
    const ended = known.filter((work) => works[work]!.ended && works[work]!.unread === 0).length;
    const reread = sum([...rereads.values()].map((list) => list.size));
    const [genre, reach] = ranked(genreReach)[0] ?? ["", 0];
    propose("coruja", perHourBand.night, total, 1 / 3);
    propose("madrugador", perHourBand.dawn, total, 1 / 4);
    propose("maratonista", binges, readDays.size, 0.15, binges >= 3);
    propose("constante", readDays.size, span, 0.7, span >= 30);
    propose("fds", weekdays[0]! + weekdays[6]!, total, 0.55, span >= 21);
    // Muitas obras e poucos capítulos de cada: quanto menor a média, mais explorador.
    if (ranking.length >= 10 && chapters / ranking.length <= 12) found.push({ score: Math.min(1.6, (12 * ranking.length) / chapters), profile: { id: "explorador", value: ranking.length, total: chapters } });
    propose("fiel", sum(order.slice(0, 2).map(([, weight]) => weight)), total, 0.75, chapters >= 30);
    propose("nostalgico", reread, chapters, 0.15, reread >= 5);
    propose("colecionador", ended, known.length, 0.5, ended >= 3);
    propose("especialista", reach, total, 0.85, ranking.length >= 4, genreName.get(genre));
    return found.sort((a, b) => b.score - a.score)[0]?.profile ?? { id: "livre", value: 0, total: 0 };
  }
}

function moment([work, item, start, , , , , offset]: RecapReading): RecapMoment {
  const day = dayOf(start, offset);
  return { day, minutes: Math.floor((localMs(start, offset) - day * DAY_MS) / MINUTE_MS), work, item };
}

function monthScene(months: Array<Map<number, number>>, year: number, from: Day, to: Day): Recap["months"] {
  const first = yearOfDay(from) === year ? monthOfDay(from) : 0;
  const shown = months.slice(first, monthOfDay(to) + 1);
  const values = shown.map((works) => sum(works.values()));
  if (values.filter((value) => value > 0).length < 3) return null;
  return { first, values, works: shown.map((works) => ranked(works)[0]?.[0] ?? null), top: topIndex(values) };
}

function authorScene({ works }: RecapHistory, ranking: number[], chaptersOf: Map<number, number>): Recap["author"] {
  const authors = new Map<string, { name: string; works: number[]; chapters: number }>();
  for (const work of ranking) {
    const name = works[work]!.author?.split(",")[0]!.trim();
    const chapters = chaptersOf.get(work) ?? 0;
    if (!name || NO_AUTHOR.test(name) || !chapters) continue;
    const author = authors.get(name.toLowerCase()) ?? { name, works: [], chapters: 0 };
    author.works.push(work);
    author.chapters += chapters;
    authors.set(name.toLowerCase(), author);
  }
  const [top, ...others] = [...authors.values()].sort((a, b) => b.chapters - a.chapters);
  if (!top || others.length < 2 || top.chapters < 3) return null;
  return { ...top, others: others.slice(0, 4).map(({ name, chapters }) => ({ name, chapters })) };
}

function genreScene(weight: Map<string, number>, name: Map<string, string>, works: RecapWork[], ranking: number[]): Recap["genres"] {
  const top = ranked(weight).filter(([, value]) => value > 0).slice(0, 5);
  if (top.length < 3) return null;
  const all = sum(top.map(([, value]) => value));
  // Arredonda sem perder a soma de 100.
  const exact = top.map(([, value]) => (value / all) * 100);
  const shares = exact.map(Math.floor);
  const byRest = exact.map((_, i) => i).sort((a, b) => exact[b]! % 1 - exact[a]! % 1);
  for (let i = 0, missing = 100 - sum(shares); i < missing; i++) shares[byRest[i]!]! += 1;
  const used = new Set<number>();
  return top.map(([key], i) => {
    const having = ranking.filter((work) => works[work]!.genres.some((genre) => genre.key === key));
    const work = having.find((candidate) => !used.has(candidate)) ?? having[0]!;
    used.add(work);
    return { key, label: name.get(key)!, share: shares[i]!, work };
  });
}

function longestStreak(days: Set<Day>): Recap["streak"] {
  let best: Recap["streak"] = null;
  for (const day of days) {
    if (days.has(day - 1)) continue;
    let to = day;
    while (days.has(to + 1)) to++;
    const length = to - day + 1;
    if (!best || length > best.days || (length === best.days && to > best.to)) best = { days: length, from: day, to };
  }
  return best;
}

function findMarathon({ items }: RecapHistory, readings: RecapReading[]): Recap["marathon"] {
  let best: RecapReading[] = [];
  let bestCount = 0;
  let run: RecapReading[] = [];
  let end = 0;
  const close = () => {
    const count = new Set(run.filter((reading) => reading[6]).map((reading) => reading[1])).size;
    if (count > bestCount) [best, bestCount] = [run, count];
    run = [];
  };
  for (const reading of readings) {
    if (run.length && reading[2] - end > BREAK_MS) close();
    run.push(reading);
    end = Math.max(run.length > 1 ? end : 0, reading[3]);
  }
  close();
  if (bestCount < MIN_CHAPTERS) return null;
  const byWork = new Map<number, number>();
  const read = new Set<number>();
  for (const [work, item, , , , , finished] of best) {
    if (!finished || read.has(item)) continue;
    read.add(item);
    add(byWork, work, 1);
  }
  const [main] = ranked(byWork)[0]!;
  const local = [...read].flatMap((item) => (items[item]!.local && items[item]!.local.pages > 2 ? [items[item]!.local] : []));
  // Páginas do meio de capítulos espalhados pela maratona: a primeira e a última costumam ser avisos.
  const pages = Array.from({ length: local.length ? 6 : 0 }, (_, i) => {
    const { id, pages: count } = local[Math.floor((i * local.length) / 6)]!;
    return { comic: id, page: 1 + ((i * 7 + 2) % (count - 2)) };
  });
  const ms = best.every((reading) => reading[4] !== null) ? sum(best.map((reading) => reading[4]!)) : null;
  return { chapters: bestCount, work: main, otherWorks: byWork.size - 1, day: dayOf(best[0]![2], best[0]![7]), ms, pages };
}

/** Os capítulos relidos no ano, por obra. A primeira leitura pode ser de outro ano. */
function findRereads(readings: RecapReading[], year: number): Map<number, Set<number>> {
  const finishedAt = new Map<number, number>();
  const found = new Map<number, Set<number>>();
  for (const [work, item, , end, , , finished, offset] of readings) {
    if (!finished) continue;
    const before = finishedAt.get(item);
    finishedAt.set(item, end);
    if (before !== undefined && end - before >= REREAD_MS && yearOfDay(dayOf(end, offset)) === year) found.set(work, (found.get(work) ?? new Set()).add(item));
  }
  return found;
}

function findReturns({ works, items }: RecapHistory, readings: RecapReading[], rereads: Map<number, Set<number>>, year: number, now: number): Recap["returns"] {
  const found: Recap["returns"] = [];
  const used = new Set<number>();
  const take = (entry: Recap["returns"][number]) => {
    used.add(entry.work);
    found.push(entry);
  };
  const reread = [...rereads].map(([work, list]) => ({ work, chapters: list.size })).sort((a, b) => b.chapters - a.chapters)[0];
  if (reread && reread.chapters >= 3) take({ kind: "reread", ...reread });

  const last = new Map<number, RecapReading>();
  const finished = new Map<number, Set<number>>();
  const gaps: Array<{ work: number; days: number }> = [];
  for (const reading of readings) {
    const [work, item, start, , , , done, offset] = reading;
    const before = last.get(work);
    if (before) gaps.push({ work, days: yearOfDay(dayOf(start, offset)) === year ? dayOf(start, offset) - dayOf(before[3], before[7]) : 0 });
    last.set(work, reading);
    if (done) finished.set(work, (finished.get(work) ?? new Set()).add(item));
  }
  const back = gaps.filter(({ work, days }) => days >= 21 && !used.has(work)).sort((a, b) => b.days - a.days)[0];
  if (back) take({ kind: "back", ...back });

  const limit = Math.min(dayOf(now), firstDay(year + 1) - 1) - 30;
  const stopped = [...last]
    .filter(([work, [, item, start, , , , , offset]]) => {
      const day = dayOf(start, offset);
      return !used.has(work) && yearOfDay(day) === year && day <= limit && (works[work]!.unread ?? 0) > 0 && (finished.get(work)?.size ?? 0) >= 2 && items[item]!.number;
    })
    .sort((a, b) => finished.get(b[0])!.size - finished.get(a[0])!.size)[0];
  if (stopped) take({ kind: "stopped", work: stopped[0], number: items[stopped[1][1]]!.number! });
  return found;
}

// ------------------------------------------------------------------------------------------------
// Textos
// ------------------------------------------------------------------------------------------------

export const MONTHS = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
export const WEEKDAYS = ["domingo", "segunda-feira", "terça-feira", "quarta-feira", "quinta-feira", "sexta-feira", "sábado"];

export const formatCount = (n: number) => n.toLocaleString("pt-BR");
export const plural = (n: number, one: string, many: string) => `${formatCount(n)} ${n === 1 ? one : many}`;
const ordinal = (date: number) => (date === 1 ? "1º" : String(date));
export const formatDay = (day: Day) => `${ordinal(dateOfDay(day))} de ${MONTHS[monthOfDay(day)]}`;
export const formatRange = (from: Day, to: Day) => (monthOfDay(from) === monthOfDay(to) ? `${ordinal(dateOfDay(from))} a ${formatDay(to)}` : `${formatDay(from)} a ${formatDay(to)}`);

export const roundHours = (ms: number) => Math.round(ms / HOUR_MS);

/** "6 horas e 12 minutos", "45 minutos". */
export function formatDuration(ms: number): string {
  const minutes = Math.max(1, Math.round(ms / MINUTE_MS));
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  return [hours && plural(hours, "hora", "horas"), rest && plural(rest, "minuto", "minutos")].filter(Boolean).join(" e ");
}

export const chapterWord = (recap: Pick<Recap, "comicsOnly">, n: number) => (recap.comicsOnly ? (n === 1 ? "HQ" : "HQs") : n === 1 ? "capítulo" : "capítulos");

/** Um valor na medida do Recap: "38 horas", "45 minutos" ou "120 capítulos". */
export function formatAmount(recap: Pick<Recap, "timed" | "comicsOnly">, value: number): string {
  if (!recap.timed) return `${formatCount(value)} ${chapterWord(recap, value)}`;
  return value >= HOUR_MS ? plural(roundHours(value), "hora", "horas") : formatDuration(value);
}

/** O total em dias corridos, sem arredondar a favor. */
export function wholeDays(ms: number): string | null {
  const days = ms / DAY_MS;
  if (days < 1) return null;
  const near = Math.ceil(days);
  if (near - days <= 0.15 && near > 1) return `São quase ${near} dias inteiros`;
  const full = Math.floor(days);
  return full === 1 ? "É mais de um dia inteiro" : `São mais de ${full} dias inteiros`;
}

export interface ProfileText {
  name: string;
  rule: string;
  title: string;
}

export const PROFILE_TEXTS: Record<ProfileId, ProfileText> = {
  coruja: { name: "Coruja", rule: "Lê mais de madrugada", title: "Você lê quando todo mundo dorme" },
  madrugador: { name: "Madrugador", rule: "Lê cedo, antes de o dia começar", title: "Você lê antes de o dia começar" },
  maratonista: { name: "Maratonista", rule: "Lê muitos capítulos de uma vez", title: "Um capítulo nunca é só um" },
  constante: { name: "Constante", rule: "Lê um pouco quase todo dia", title: "Quase todo dia tem leitura" },
  fds: { name: "Fim de\nsemana", rule: "Guarda a leitura para sábado e domingo", title: "Sábado e domingo são da leitura" },
  explorador: { name: "Explorador", rule: "Abre muitas obras diferentes", title: "Sempre cabe mais uma obra" },
  fiel: { name: "Fiel", rule: "Passa o ano em uma ou duas obras", title: "Quando gosta, você fica" },
  nostalgico: { name: "Nostálgico", rule: "Relê o que já leu", title: "Você volta para o que ama" },
  colecionador: { name: "Colecionador\nde finais", rule: "Termina quase tudo o que começa", title: "Você vai até o último capítulo" },
  especialista: { name: "Especialista", rule: "Lê quase sempre o mesmo gênero", title: "Você sabe do que gosta" },
  livre: { name: "Leitor\nlivre", rule: "Não se prende a nenhum padrão", title: "Você lê do seu jeito" },
};

/** A prova do perfil, com os números da pessoa. */
export function profileProof(recap: Recap): string {
  const { id, value, total, genre } = recap.profile;
  // "76 das suas 214 horas" e, com menos de uma hora, "45 minutos das suas 3 horas".
  const share = () => {
    if (!recap.timed) return `${formatCount(value)} ${recap.comicsOnly ? "das suas" : "dos seus"} ${formatAmount(recap, total)}`;
    return roundHours(value) >= 1 && roundHours(total) >= 2 ? `${formatCount(roundHours(value))} das suas ${formatAmount(recap, total)}` : `${formatDuration(value)} de ${formatDuration(total)}`;
  };
  const verb = recap.timed || value !== 1 ? "foram" : "foi";
  switch (id) {
    case "coruja":
      return `${share()} ${verb} entre 22 h e 4 h`;
    case "madrugador":
      return `${share()} ${verb} entre 4 h e 8 h`;
    case "maratonista":
      return `Em ${plural(value, "dia", "dias")} você leu 15 ou mais ${chapterWord(recap, 15)}`;
    case "constante":
      return `Você leu em ${formatCount(value)} de ${plural(total, "dia", "dias")}`;
    case "fds":
      return `${share()} ${verb} no fim de semana`;
    case "explorador":
      return `Você leu ${plural(value, "obra", "obras")}`;
    case "fiel":
      return `${share()} ${verb} em ${recap.works.length === 1 ? "uma obra" : "duas obras"}`;
    case "nostalgico":
      return `Você releu ${formatCount(value)} ${chapterWord(recap, value)}`;
    case "colecionador":
      return `${formatCount(value)} ${value === 1 ? "obra chegou" : "obras chegaram"} ao fim`;
    case "especialista":
      return `${share()} ${verb} em obras de ${genre?.toLowerCase() ?? "um gênero"}`;
    case "livre":
      return "Sem hora, gênero ou ritmo fixo";
  }
}
