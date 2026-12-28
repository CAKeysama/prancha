// Estado da guia Explorar, fora dos componentes: o que as fontes responderam continua aqui quando a pessoa
// vai para outra tela, e a volta mostra tudo na hora. Cada fonte tem a sua entrada por pesquisa, carrega no
// seu tempo e só é consultada de novo quando a resposta passou do prazo, quando falhou ou quando a pessoa pede.
// As obras em si ficam no SQLite (o backend grava cada página): aqui fica só a lista que cada fonte mandou.
// A lista chega antes das obras: muitas fontes não dizem os gêneros nela, e nenhuma obra aparece antes de os detalhes
// dela serem conferidos. Cada uma entra no lugar assim que passa, começando pelas do topo.
import type { BrowsePage, SeriesCard, SourceSummary } from "@prancha/shared/domain/online";
import { ApiError, api, errorMessage } from "@prancha/shared/services/api";
import { reportTiming } from "@prancha/shared/services/telemetry";
import { siteAnswered } from "./parts";

export type Mode = "popular" | "latest" | "following";

export interface Search {
  mode: Mode;
  query: string;
  kind: string;
}

/** Uma obra da lista, ou só o número dela enquanto os detalhes não foram conferidos. */
export type Slot = SeriesCard | number;

export interface Section {
  source: SourceSummary;
  status: "loading" | "ready" | "failed";
  /** A lista na ordem da fonte, com o lugar das obras que ainda não podem aparecer. */
  items: Slot[];
  /** As obras de `items` que já podem aparecer. */
  results: SeriesCard[];
  page: number;
  hasMore: boolean;
  unverified: number;
  /** Conferindo obras ou buscando páginas para completar a leva. */
  loadingMore: boolean;
  /** Quantas obras da fonte estão na tela. Cresce de STEP em STEP. */
  shown: number;
  error: string | null;
  /** O site pediu uma verificação anti-robô. */
  protected: boolean;
  /** Atualizando em segundo plano, com a lista anterior na tela. */
  refreshing: boolean;
  /** A última atualização falhou: a lista na tela é a anterior. */
  refreshError: string | null;
  /** Quando a lista na tela chegou da fonte, ou 0. */
  updatedAt: number;
}

interface Entry extends Section {
  /** Só a operação mais nova grava: a resposta de uma consulta antiga não passa por cima de uma nova. */
  token: number;
  /** Consultas desta entrada que ainda estão no backend, para cancelar. */
  requests: Set<string>;
  /** Quantas obras a entrada precisa ter. Um clique durante uma busca aumenta a meta da busca que já está andando. */
  goal: number;
  /** Quando a fonte foi consultada pela última vez, com ou sem sucesso. */
  checkedAt: number;
}

/** Por quanto tempo a lista de uma fonte vale sem consultar de novo. */
export const EXPLORE_TTL_MS = 15 * 60 * 1000;
/** Uma fonte que falhou só é consultada sozinha de novo depois disto. Antes, só pelo botão. */
export const RETRY_AFTER_MS = 60 * 1000;
/** Quantas consultas às fontes ficam abertas ao mesmo tempo, somando todas as pesquisas. */
export const CONCURRENT_REQUESTS = 5;
/** Uma fonte que demora mais que isto deixa a vez para a próxima da fila, e continua esperando a resposta. */
export const SLOW_REQUEST_MS = 8000;
/** Obras conferidas ao mesmo tempo, por fonte e no total. Cada extensão ainda limita os pedidos ao site dela. */
const CHECKS_PER_SOURCE = 4;
const CONCURRENT_CHECKS = 12;
/** Falhas seguidas ao conferir obras: a fonte está com problema, e o resto fica para outra tentativa. */
const MAX_CHECK_FAILURES = 3;
/** "Mostrar mais" põe na tela mais esta quantidade de obras por clique. */
export const STEP = 10;
/** Teto de páginas pedidas à fonte num clique, para uma fonte que só repete obras não ficar pedindo para sempre. */
const MAX_PAGES_PER_STEP = 5;
/** As listas de Populares e Recentes que ficam para a próxima abertura do app. Só os números das obras. */
const SAVED_KEY = "prancha.explore";
const SAVED_ITEMS = 30;
const SAVED_LISTS = 40;
/** Fontes atualizadas em segundo plano depois de o app abrir. */
const PREFETCH_SOURCES = 6;
/** Pesquisas guardadas. A mais antiga sai primeiro. */
const MAX_SEARCHES = 20;

export const keyOf = (source: SourceSummary) => `${source.extensionId}/${source.sourceId}`;

/** Com texto, a pesquisa vale para qualquer modo. */
export function searchKey({ mode, query, kind }: Search): string {
  return query ? `search\n${query}\n${kind}` : `${mode}\n\n${kind}`;
}

const entries = new Map<string, Entry>();
const searchesUsed = new Map<string, number>();
const titlesShown = new Map<string, number>();
const listeners = new Set<() => void>();
let version = 0;
let requestCounter = 0;
/** Quantas consultas foram evitadas porque a lista guardada ainda valia. */
let reused = 0;

function changed() {
  version++;
  for (const listener of listeners) listener();
}

export function subscribeExplore(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export const exploreVersion = () => version;

export function exploreStats() {
  return { reused, entries: entries.size };
}

const entryKey = (search: string, source: SourceSummary) => `${search}#${keyOf(source)}`;

export function sectionOf(search: Search, source: SourceSummary): Section | undefined {
  return entries.get(entryKey(searchKey(search), source));
}

export function titlesShownFor(search: Search): number {
  return titlesShown.get(searchKey(search)) ?? STEP;
}

export function setTitlesShown(search: Search, count: number) {
  titlesShown.set(searchKey(search), count);
  changed();
}

// --- Filas das consultas: um número máximo abertas, na ordem em que foram pedidas. ---

class Queue {
  private active = 0;
  private waiting: Array<() => void> = [];

  constructor(
    private readonly size: number,
    private readonly slowAfter?: number,
  ) {}

  async run<T>(task: () => Promise<T>): Promise<T> {
    if (this.active >= this.size) await new Promise<void>((resolve) => this.waiting.push(resolve));
    this.active++;
    let done = false;
    const leave = () => {
      if (done) return;
      done = true;
      this.active = Math.max(0, this.active - 1);
      this.waiting.shift()?.();
    };
    const slow = this.slowAfter === undefined ? undefined : setTimeout(leave, this.slowAfter);
    try {
      return await task();
    } finally {
      clearTimeout(slow);
      leave();
    }
  }

  reset() {
    this.waiting.splice(0).forEach((resolve) => resolve());
    this.active = 0;
  }
}

const lists = new Queue(CONCURRENT_REQUESTS, SLOW_REQUEST_MS);
const checks = new Queue(CONCURRENT_CHECKS);

function fetchPage(requestId: string, source: SourceSummary, search: Search, page: number): Promise<BrowsePage> {
  const kind = search.kind || null;
  if (search.query) return api.sourceSearch(requestId, source, search.query, page, kind);
  return search.mode === "latest" ? api.sourceLatest(requestId, source, page, kind) : api.sourcePopular(requestId, source, page, kind);
}

function isCancelled(error: unknown): boolean {
  return error instanceof ApiError && error.code === "extension_cancelled";
}

const isCard = (slot: Slot): slot is SeriesCard => typeof slot !== "number";
const slotId = (slot: Slot) => (isCard(slot) ? slot.id : slot);

/** Altera a entrada só se a operação `token` ainda for a mais nova. */
function patch(key: string, token: number, change: Partial<Omit<Entry, "results">>): boolean {
  const entry = entries.get(key);
  if (!entry || entry.token !== token) return false;
  entries.set(key, { ...entry, ...change, results: change.items ? change.items.filter(isCard) : entry.results });
  changed();
  return true;
}

class Stale extends Error {}

/** Um pedido ao backend, pela fila. O que ficou velho enquanto esperava a vez nem chega à fonte. */
async function request<T>(queue: Queue, key: string, token: number, call: (id: string, entry: Entry) => Promise<T>): Promise<T> {
  const current = () => {
    const entry = entries.get(key);
    if (!entry || entry.token !== token) throw new Stale();
    return entry;
  };
  current();
  const answer = await queue.run(async () => {
    const entry = current();
    const id = `explore-${++requestCounter}`;
    entry.requests.add(id);
    try {
      return await call(id, entry);
    } finally {
      entry.requests.delete(id);
    }
  });
  current();
  return answer;
}

function cancelRequests(entry: Entry) {
  for (const id of entry.requests) void api.sourceCancel(id).catch(() => undefined);
  entry.requests.clear();
}

type Loaded = Pick<Section, "items" | "page" | "hasMore" | "unverified">;

function slotsOf(page: BrowsePage): Slot[] {
  if (!page.pending?.length) return page.results;
  const cards = new Map(page.results.map((card) => [card.id, card]));
  return (page.order ?? page.pending).map((id) => cards.get(id) ?? id);
}

function merge(items: Slot[], more: Slot[]): Slot[] {
  const known = new Set(items.map(slotId));
  return [...items, ...more.filter((slot) => !known.has(slotId(slot)))];
}

const asLoaded = (page: BrowsePage): Loaded => ({ items: slotsOf(page), page: 1, hasMore: page.hasMore, unverified: page.unverified ?? 0 });

const protectedBy = (e: unknown) => e instanceof ApiError && e.code === "source_protected";

/** Quantas obras a leva precisa ter, e quantas páginas ainda dá para pedir por ela. */
interface Target {
  goal: () => number;
  maxPages: number;
  /** Numa pesquisa, a obra procurada pode ser a última da página: todas são conferidas. */
  checkAll: boolean;
}

/**
 * Confere as obras da lista, das primeiras para as últimas, e pede as próximas páginas até ter a leva. `state` vai sendo
 * trocado, e `publish` recebe cada passo. As que não puderam ser conferidas saem da lista e contam em `unverified`.
 */
async function collect(key: string, token: number, search: Search, state: Loaded, target: Target, publish: (state: Loaded) => void): Promise<void> {
  const update = (change: Partial<Loaded>) => {
    Object.assign(state, change);
    publish({ ...state });
  };
  const count = () => state.items.reduce((total: number, slot) => (isCard(slot) ? total + 1 : total), 0);
  for (let pages = 0; ; ) {
    await checkPending(key, token, state, target, count, update);
    if (count() >= target.goal() || !state.hasMore || pages >= target.maxPages) return;
    const page = await request(lists, key, token, (id, entry) => fetchPage(id, entry.source, search, state.page + 1));
    pages++;
    update({ items: merge(state.items, slotsOf(page)), page: state.page + 1, hasMore: page.hasMore, unverified: state.unverified + (page.unverified ?? 0) });
  }
}

async function checkPending(key: string, token: number, state: Loaded, target: Target, count: () => number, update: (change: Partial<Loaded>) => void) {
  const taken = new Set<number>();
  let running = 0;
  let failures = 0;
  let stopped: unknown = null;
  const next = () => {
    if (stopped || (!target.checkAll && count() + running >= target.goal())) return undefined;
    return state.items.find((slot): slot is number => !isCard(slot) && !taken.has(slot));
  };
  const worker = async () => {
    for (let id = next(); id !== undefined; id = next()) {
      const series = id;
      taken.add(series);
      running++;
      try {
        const card = await request(checks, key, token, (requestId) => api.seriesCheck(requestId, series));
        failures = 0;
        update({ items: state.items.flatMap((slot) => (slot === series ? (card ? [card] : []) : [slot])) });
      } catch (e) {
        if (e instanceof Stale || isCancelled(e)) throw e;
        failures++;
        // Com o site pedindo verificação, nenhuma das outras vai passar.
        if (failures >= MAX_CHECK_FAILURES || protectedBy(e)) stopped ??= e;
        update({ items: state.items.filter((slot) => slot !== series), unverified: state.unverified + 1 });
      } finally {
        running--;
      }
    }
  };
  // Uma obra bloqueada ou que falhou deixa a leva incompleta depois de os outros terem parado: por isso a volta.
  while (next() !== undefined) await Promise.all(Array.from({ length: CHECKS_PER_SOURCE }, worker));
  if (!stopped) return;
  const left = state.items.filter((slot) => !isCard(slot)).length;
  if (left > 0) update({ items: state.items.filter(isCard), unverified: state.unverified + left });
  if (count() === 0 || protectedBy(stopped)) throw stopped;
}

export const pendingIn = (section: Section) => section.items.length > section.results.length;

/** O que a grade mostra: as obras prontas e, enquanto a leva não se completa, o lugar das que ainda vêm. */
export function visibleSlots(section: Section): Slot[] {
  if (!section.loadingMore) return section.results.slice(0, section.shown);
  const slots = section.items.slice(0, section.shown);
  const missing = section.hasMore ? section.shown - slots.length : 0;
  return [...slots, ...Array.from({ length: missing }, (_, i) => -1 - i)];
}

/** Completa a leva de obras da entrada, mostrando cada uma assim que ela pode aparecer. */
async function fill(key: string, search: Search) {
  const start = entries.get(key);
  if (!start || start.loadingMore || start.status !== "ready") return;
  const checkAll = Boolean(search.query);
  if (!(checkAll && pendingIn(start)) && (start.results.length >= start.goal || !(start.hasMore || pendingIn(start)))) return;
  const token = start.token;
  patch(key, token, { loadingMore: true });
  const { items, page, hasMore, unverified } = start;
  const target: Target = { goal: () => entries.get(key)?.goal ?? 0, maxPages: MAX_PAGES_PER_STEP, checkAll };
  try {
    await collect(key, token, search, { items, page, hasMore, unverified }, target, (state) => patch(key, token, state));
    save(key);
  } catch (e) {
    if (!(e instanceof Stale) && !isCancelled(e)) {
      const nothing = entries.get(key)?.results.length === 0;
      const failure = { error: errorMessage(e), protected: protectedBy(e), checkedAt: Date.now() };
      patch(key, token, nothing || protectedBy(e) ? { ...failure, status: "failed" } : failure);
    }
  } finally {
    patch(key, token, { loadingMore: false });
  }
}

function blank(source: SourceSummary): Entry {
  return { source, status: "loading", items: [], results: [], page: 1, hasMore: false, unverified: 0, loadingMore: false, shown: STEP, error: null, protected: false, refreshing: false, refreshError: null, updatedAt: 0, token: 0, requests: new Set(), goal: STEP, checkedAt: 0 };
}

/** A primeira leva da fonte. O que a fonte já tinha mandado fica na tela até a resposta chegar. */
async function load(key: string, search: Search) {
  const before = entries.get(key)!;
  cancelRequests(before);
  const token = before.token + 1;
  const started = performance.now();
  entries.set(key, { ...before, token, status: "loading", error: null, protected: false, loadingMore: false, refreshing: false, refreshError: null, goal: STEP, shown: STEP });
  changed();
  try {
    const page = await request(lists, key, token, (id, entry) => fetchPage(id, entry.source, search, 1));
    siteAnswered(before.source.sourceId);
    patch(key, token, { ...asLoaded(page), status: "ready", updatedAt: Date.now(), checkedAt: Date.now() });
  } catch (e) {
    if (e instanceof Stale) return;
    if (isCancelled(e)) {
      // Abandonada: na próxima visita, começa de novo.
      if (entries.get(key)?.token === token) entries.delete(key);
      changed();
      return;
    }
    patch(key, token, { status: "failed", error: errorMessage(e), protected: protectedBy(e), checkedAt: Date.now() });
    return;
  }
  // Conta até a primeira obra aparecer, que é o que a pessoa espera.
  const stop = subscribeExplore(() => {
    const entry = entries.get(key);
    const shown = entry?.token === token && entry.status === "ready" && (entry.results.length > 0 || !entry.loadingMore);
    if (shown) reportTiming("explore_results", performance.now() - started);
    if (shown || entry?.token !== token || entry.status === "failed") stop();
  });
  // A primeira leva já chega com STEP obras, mesmo quando a fonte manda menos por página.
  await fill(key, search);
  save(key);
  changed();
  stop();
}

/**
 * Consulta a fonte de novo com a lista anterior na tela, e troca tudo de uma vez quando a resposta chega,
 * com as obras que estavam à mostra. Se falhar, a lista anterior fica e o problema aparece discreto.
 */
async function refresh(key: string, search: Search) {
  const before = entries.get(key)!;
  if (before.refreshing) return;
  cancelRequests(before);
  const token = before.token + 1;
  entries.set(key, { ...before, token, refreshing: true, loadingMore: false, refreshError: null });
  changed();
  try {
    const state = asLoaded(await request(lists, key, token, (id, entry) => fetchPage(id, entry.source, search, 1)));
    siteAnswered(before.source.sourceId);
    const want = () => Math.max(entries.get(key)?.shown ?? 0, STEP);
    await collect(key, token, search, state, { goal: want, maxPages: Math.max(before.page, MAX_PAGES_PER_STEP) - 1, checkAll: Boolean(search.query) }, () => undefined);
    patch(key, token, { ...state, status: "ready", error: null, protected: false, refreshing: false, loadingMore: false, goal: want(), updatedAt: Date.now(), checkedAt: Date.now() });
    save(key);
  } catch (e) {
    if (e instanceof Stale) return;
    if (isCancelled(e)) {
      patch(key, token, { refreshing: false });
      return;
    }
    patch(key, token, { refreshing: false, refreshError: errorMessage(e), protected: protectedBy(e), checkedAt: Date.now() });
  }
}

// --- As listas da última vez, para a tela já abrir com obras. ---

interface SavedList {
  ids: number[];
  hasMore: boolean;
  at: number;
}

function savedLists(): Record<string, SavedList> {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(SAVED_KEY) ?? "{}");
    return saved && typeof saved === "object" ? (saved as Record<string, SavedList>) : {};
  } catch {
    return {};
  }
}

/** Guarda a lista desta entrada. As pesquisas por texto ficam de fora: raramente se repetem. */
function save(key: string) {
  const entry = entries.get(key);
  if (!entry || entry.status !== "ready" || entry.results.length === 0 || key.startsWith("search\n")) return;
  const saved = { ...savedLists(), [key]: { ids: entry.results.slice(0, SAVED_ITEMS).map((card) => card.id), hasMore: entry.hasMore, at: entry.updatedAt } };
  const newest = Object.entries(saved).sort((a, b) => b[1].at - a[1].at);
  try {
    localStorage.setItem(SAVED_KEY, JSON.stringify(Object.fromEntries(newest.slice(0, SAVED_LISTS))));
  } catch {
    // Sem espaço ou sem armazenamento: a próxima abertura consulta as fontes, como na primeira vez.
  }
}

/** A entrada nova começa pela lista da última vez, se houver, e só consulta a fonte se ela já venceu. */
async function begin(key: string, search: Search) {
  const list = savedLists()[key];
  if (!list || !Array.isArray(list.ids)) return load(key, search);
  const { token, source } = entries.get(key)!;
  const known = await api.seriesCards(list.ids).catch(() => null);
  // A extensão pode ter saído e voltado, e o número da obra ser de outra fonte.
  const items = (known ?? []).filter((card) => card.extensionId === source.extensionId && card.sourceId === source.sourceId);
  if (entries.get(key)?.token !== token) return;
  if (items.length === 0) return load(key, search);
  patch(key, token, { status: "ready", items, hasMore: Boolean(list.hasMore), updatedAt: list.at, checkedAt: list.at });
  if (stale(entries.get(key)!, Date.now())) return refresh(key, search);
}

/**
 * Logo depois de o app abrir: quem já usa o Explorar encontra Populares pronto e atualizado. Nada acontece para quem nunca
 * abriu a tela, e para quem já está nela.
 */
export async function prefetchExplore() {
  if (entries.size > 0) return;
  const search: Search = { mode: "popular", query: "", kind: "" };
  const saved = savedLists();
  const used = (source: SourceSummary) => saved[entryKey(searchKey(search), source)]?.at ?? 0;
  if (Object.keys(saved).length === 0) return;
  const sources = (await api.sources()).filter((source) => used(source) > 0).sort((a, b) => used(b) - used(a));
  if (entries.size === 0) ensure(search, sources.slice(0, PREFETCH_SOURCES));
}

function stale(entry: Entry, now: number): boolean {
  if (entry.refreshing || entry.loadingMore || entry.status === "loading") return false;
  if (now - entry.checkedAt < RETRY_AFTER_MS) return false;
  return entry.status === "failed" || entry.refreshError !== null || now - entry.updatedAt > EXPLORE_TTL_MS;
}

/** Deixa de lado o que outras pesquisas ainda carregavam: a pessoa mudou de ideia. As listas prontas continuam guardadas. */
function abandonOthers(current: string) {
  let touched = false;
  for (const [key, entry] of entries) {
    if (key.startsWith(`${current}#`) || (entry.status !== "loading" && !entry.refreshing && !entry.loadingMore)) continue;
    cancelRequests(entry);
    touched = true;
    if (entry.status === "loading") entries.delete(key);
    else entries.set(key, { ...entry, token: entry.token + 1, refreshing: false, loadingMore: false });
  }
  if (touched) changed();
}

function evict(current: string) {
  searchesUsed.set(current, Date.now());
  if (searchesUsed.size <= MAX_SEARCHES) return;
  const oldest = [...searchesUsed].filter(([key]) => key !== current).sort((a, b) => a[1] - b[1]);
  for (const [key] of oldest.slice(0, searchesUsed.size - MAX_SEARCHES)) {
    searchesUsed.delete(key);
    titlesShown.delete(key);
    for (const [entry, value] of entries) {
      if (entry.startsWith(`${key}#`)) {
        cancelRequests(value);
        entries.delete(entry);
      }
    }
  }
}

/**
 * A tela abriu, ou a pesquisa mudou: consulta só as fontes sem lista, com lista vencida ou que falharam há algum tempo.
 * Uma lista dentro do prazo aparece como está, sem consulta.
 */
export function ensure(search: Search, sources: SourceSummary[]) {
  const current = searchKey(search);
  abandonOthers(current);
  evict(current);
  const now = Date.now();
  let added = false;
  const toLoad: string[] = [];
  const toRefresh: string[] = [];
  const toResume: string[] = [];
  const toBegin: string[] = [];
  for (const source of sources) {
    const key = entryKey(current, source);
    const entry = entries.get(key);
    if (!entry) {
      entries.set(key, blank(source));
      added = true;
      toBegin.push(key);
    } else if (stale(entry, now)) {
      (entry.status === "failed" ? toLoad : toRefresh).push(key);
    } else if (entry.status === "ready") {
      reused++;
      // A pessoa tinha saído no meio da conferência: continua de onde parou.
      if (!entry.loadingMore && !entry.refreshing && pendingIn(entry)) toResume.push(key);
    }
  }
  if (added) changed();
  for (const key of toBegin) void begin(key, search);
  for (const key of toLoad) void load(key, search);
  for (const key of toResume) void fill(key, search);
  for (const key of toRefresh) void refresh(key, search);
}

/** Só a fonte pedida: as outras já responderam, e o que elas trouxeram continua na tela. */
export function retry(search: Search, source: SourceSummary) {
  const key = entryKey(searchKey(search), source);
  const entry = entries.get(key);
  if (!entry) return ensure(search, [source]);
  if (entry.status === "ready") void refresh(key, search);
  else void load(key, search);
}

/** Atualização pedida pela pessoa: todas as fontes da pesquisa, menos as que já estão carregando. */
export function refreshAll(search: Search, sources: SourceSummary[]) {
  for (const source of sources) {
    const entry = entries.get(entryKey(searchKey(search), source));
    if (!entry) ensure(search, [source]);
    else if (entry.status !== "loading" && !entry.refreshing) retry(search, source);
  }
}

/** Primeiro mostra o que já veio da fonte. Só pede outra página quando falta obra para completar a leva. */
export function showMore(search: Search, source: SourceSummary) {
  const key = entryKey(searchKey(search), source);
  const entry = entries.get(key);
  if (!entry || entry.status !== "ready") return;
  const shown = entry.shown + STEP;
  patch(key, entry.token, { shown, goal: Math.max(entry.goal, shown) });
  void fill(key, search);
}

/** Na pesquisa em várias fontes, a leva é de títulos. Faltando título, cada fonte que tem mais manda a próxima página. */
export function moreTitles(search: Search, sources: SourceSummary[]) {
  const current = searchKey(search);
  for (const source of sources) {
    const key = entryKey(current, source);
    const entry = entries.get(key);
    if (!entry || entry.status !== "ready" || !(entry.hasMore || pendingIn(entry)) || entry.loadingMore || entry.refreshing) continue;
    patch(key, entry.token, { goal: entry.results.length + 1 });
    void fill(key, search);
  }
}

/** Esquece tudo e cancela o que estava andando. Para os testes, que começam cada caso do zero. */
export function resetExplore({ keepSaved = false } = {}) {
  if (!keepSaved) localStorage.removeItem(SAVED_KEY);
  for (const entry of entries.values()) cancelRequests(entry);
  entries.clear();
  searchesUsed.clear();
  titlesShown.clear();
  lists.reset();
  checks.reset();
  reused = 0;
  changed();
}
