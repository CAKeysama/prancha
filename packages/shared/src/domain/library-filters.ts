// Filtros da biblioteca com três estados (ignorar, incluir, excluir), guardados por lista nas configurações.

import type { ParsedSearch } from "./library-search";
import { FORMAT_LABELS, type ComicFormat, type LibraryQuery, type ReadStatus, type SortKey } from "./types";

export type Tri = "include" | "exclude";

export interface ChipFilters {
  statuses: Partial<Record<ReadStatus, Tri>>;
  favorites: Tri | null;
  formats: Partial<Record<ComicFormat, Tri>>;
}

/** O que fica salvo de cada lista. A ordenação só nas listas que não usam a da biblioteca principal. */
export interface SavedFilters extends ChipFilters {
  sort?: SortKey;
  desc?: boolean;
}

export const NO_FILTERS: ChipFilters = { statuses: {}, favorites: null, formats: {} };

/** Quantas listas guardam filtros. Coleções apagadas deixam de ser lembradas com o tempo. */
export const MAX_SAVED_LISTS = 50;

const STATUSES: readonly ReadStatus[] = ["unread", "reading", "completed"];
const FORMATS = Object.keys(FORMAT_LABELS) as ComicFormat[];
const SORTS: readonly SortKey[] = ["title", "added", "opened", "progress", "recentProgress"];

/** Ignorar → incluir → excluir → ignorar. */
export function nextTri(state: Tri | null | undefined): Tri | null {
  if (!state) return "include";
  return state === "include" ? "exclude" : null;
}

export function countFilters(f: ChipFilters): number {
  return Object.keys(f.statuses).length + Object.keys(f.formats).length + (f.favorites ? 1 : 0);
}

const pick = <K extends string>(map: Partial<Record<K, Tri>>, state: Tri) => (Object.keys(map) as K[]).filter((k) => map[k] === state);

/**
 * Junta chips, pesquisa e a base da lista numa consulta. Estados incluídos pelos chips e por `estado:` somam;
 * numa lista que já restringe os estados (Continuar lendo), sobra só o que cabe nela.
 */
export function buildQuery(base: LibraryQuery, chips: ChipFilters, search: ParsedSearch): LibraryQuery {
  const included = [...new Set([...pick(chips.statuses, "include"), ...search.statuses])];
  const excluded = [...new Set([...pick(chips.statuses, "exclude"), ...search.excludeStatuses, ...(base.excludeStatuses ?? [])])];
  let statuses = base.statuses;
  if (included.length) {
    statuses = base.statuses ? included.filter((s) => base.statuses?.includes(s)) : included;
    // Nada cabe: exclui todos para a lista ficar vazia (lista vazia de estados quer dizer "qualquer um").
    if (statuses.length === 0) excluded.push(...STATUSES.filter((s) => !excluded.includes(s)));
  }
  const formats = pick(chips.formats, "include");
  const excludeFormats = pick(chips.formats, "exclude");
  return {
    ...base,
    text: undefined,
    words: search.words.length ? search.words : undefined,
    excludedWords: search.excludedWords.length ? search.excludedWords : undefined,
    fields: search.fields.length ? search.fields : undefined,
    statuses: statuses?.length ? statuses : undefined,
    excludeStatuses: excluded.length ? excluded : undefined,
    favoritesOnly: chips.favorites === "include" || base.favoritesOnly,
    excludeFavorites: chips.favorites === "exclude" || undefined,
    formats: formats.length ? formats : base.formats,
    excludeFormats: excludeFormats.length ? excludeFormats : undefined,
  };
}

function sanitizeTriMap<K extends string>(value: unknown, keys: readonly K[]): Partial<Record<K, Tri>> {
  const out: Partial<Record<K, Tri>> = {};
  if (!value || typeof value !== "object") return out;
  for (const key of keys) {
    const state = (value as Record<string, unknown>)[key];
    if (state === "include" || state === "exclude") out[key] = state;
  }
  return out;
}

function sanitizeOne(value: unknown): SavedFilters | null {
  if (!value || typeof value !== "object") return null;
  const o = value as Record<string, unknown>;
  const saved: SavedFilters = {
    statuses: sanitizeTriMap(o.statuses, STATUSES),
    favorites: o.favorites === "include" || o.favorites === "exclude" ? o.favorites : null,
    formats: sanitizeTriMap(o.formats, FORMATS),
  };
  if (typeof o.sort === "string" && (SORTS as readonly string[]).includes(o.sort)) saved.sort = o.sort as SortKey;
  if (typeof o.desc === "boolean") saved.desc = o.desc;
  return saved;
}

/** Valida o que veio das configurações: chaves e valores desconhecidos somem, e só as últimas listas ficam. */
export function sanitizeLibraryFilters(value: unknown): Record<string, SavedFilters> {
  const out: Record<string, SavedFilters> = {};
  if (!value || typeof value !== "object" || Array.isArray(value)) return out;
  const entries = Object.entries(value as Record<string, unknown>).slice(-MAX_SAVED_LISTS);
  for (const [key, raw] of entries) {
    if (!key || key.length > 80) continue;
    const saved = sanitizeOne(raw);
    if (saved) out[key] = saved;
  }
  return out;
}

const isEmpty = (f: SavedFilters) => countFilters(f) === 0 && f.sort === undefined && f.desc === undefined;

/**
 * Guarda os filtros de uma lista. A lista mexida por último vai para o fim, e as mais antigas saem
 * quando passa de `MAX_SAVED_LISTS`. Sem filtro nenhum, a lista é esquecida.
 */
export function rememberFilters(all: Record<string, SavedFilters>, key: string, filters: SavedFilters): Record<string, SavedFilters> {
  const rest = Object.fromEntries(Object.entries(all).filter(([k]) => k !== key));
  if (isEmpty(filters)) return rest;
  const entries = [...Object.entries(rest), [key, filters] as const];
  return Object.fromEntries(entries.slice(-MAX_SAVED_LISTS));
}
