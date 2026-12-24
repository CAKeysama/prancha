import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { TitledHint } from "../../components/Hint";
import { Ban, Check, LayoutGrid, List, Search, SearchX, SlidersHorizontal, X } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { Button, IconButton } from "../../components/Button";
import { Chip as FilterChip, ChipRow, SearchBar, Sheet } from "../../components/Compact";
import { EmptyState, ErrorState, Spinner } from "../../components/Feedback";
import { Segmented, Select } from "../../components/Form";
import { PageHeader } from "../../components/PageHeader";
import { cn } from "../../components/cn";
import { buildQuery, countFilters, nextTri, NO_FILTERS, rememberFilters, type ChipFilters, type SavedFilters, type Tri } from "@prancha/shared/domain/library-filters";
import { itemCountLabel, itemKey, mergeItems, seriesMatches } from "@prancha/shared/domain/library-items";
import { rangeKeys, selectionOf, toggled, visibleOnly } from "@prancha/shared/domain/library-selection";
import { parseLibrarySearch } from "@prancha/shared/domain/library-search";
import { STATUS_LABELS } from "@prancha/shared/domain/progress";
import { FORMAT_LABELS, type ComicFormat, type LibraryQuery, type ReadStatus, type SortKey } from "@prancha/shared/domain/types";
import { api } from "@prancha/shared/services/api";
import { useLibraryData } from "../../app/library-events";
import { useSettings } from "../../app/settings-context";
import { useScrollMemory } from "../../app/scroll-memory";
import { LibraryTabs } from "../../app/MobileNav";
import { useNav } from "../../app/navigation";
import { useCompact } from "../../app/platform";
import { AddComicsButtons } from "./AddComicsButtons";
import { BatchBar } from "./BatchBar";
import { ComicCollectionView } from "./ComicCollectionView";
import { SelectionContext, type SelectionApi } from "./selection";
import { useLibrarySeries } from "./use-library-series";

interface LibraryPreset {
  title: string;
  subtitle?: ReactNode;
  base: LibraryQuery;
  /** A biblioteca principal persiste ordenação e permite todos os filtros. */
  persistSort?: boolean;
  defaultSort?: SortKey;
  defaultDesc?: boolean;
  allowStatusFilter?: boolean;
  emptyIcon: LucideIcon;
  emptyTitle: string;
  emptyText?: ReactNode;
  emptyActions?: ReactNode;
  headerActions?: ReactNode;
  onBack?: () => void;
  backLabel?: string;
  collectionId?: number;
  /** Onde os filtros desta lista ficam salvos (`library`, `collection:3`…). Sem ela, o título. */
  filterKey?: string;
}

/** Ordenação em um único seletor (campo e direção juntos, com nomes que dizem o resultado). */
const SORT_OPTIONS: Array<{ value: string; label: string }> = [
  { value: "title:asc", label: "Título (A–Z)" },
  { value: "title:desc", label: "Título (Z–A)" },
  { value: "added:desc", label: "Adicionados recentemente" },
  { value: "added:asc", label: "Adicionados há mais tempo" },
  { value: "opened:desc", label: "Abertos recentemente" },
  { value: "progress:desc", label: "Mais lidos" },
  { value: "progress:asc", label: "Menos lidos" },
];

function ActiveChip({ label, exclude, onRemove }: { label: string; exclude?: boolean; onRemove: () => void }) {
  return (
    <span
      className={cn(
        "inline-flex h-6 items-center gap-1 rounded-full border pr-1 pl-2.5 text-sm",
        exclude ? "border-danger/50 bg-danger-subtle text-danger" : "border-accent/50 bg-accent-subtle text-accent-fg",
      )}
    >
      {label}
      <button type="button" onClick={onRemove} aria-label={`Limpar filtro ${label}`} className="inline-flex size-6 items-center justify-center rounded-full hover:bg-hover">
        <X size={12} aria-hidden />
      </button>
    </span>
  );
}

const TRI_TEXT: Record<Tri, string> = { include: "incluído", exclude: "excluído" };

/** Rótulo de um filtro ativo: excluir aparece como "Exceto …". */
const activeLabel = (label: string, state: Tri) => (state === "exclude" ? `Exceto ${label}` : label);

/** Chip de três estados da folha do celular: incluir, excluir (com o ícone de proibido) ou sem filtro. */
function SheetChip({ label, state, onClick }: { label: string; state: Tri | undefined; onClick: () => void }) {
  return (
    <FilterChip selected={Boolean(state)} icon={state === "exclude" ? Ban : undefined} aria-label={state ? activeLabel(label, state) : label} onClick={onClick}>
      {label}
    </FilterChip>
  );
}

/** Filtros ficam um nível abaixo (revelação progressiva); o botão mostra quantos estão ativos. */
function FilterButton(props: {
  allowStatus: boolean;
  allowFavorites: boolean;
  filters: ChipFilters;
  onToggleStatus: (s: ReadStatus) => void;
  onFavorites: (v: Tri | null) => void;
  onToggleFormat: (f: ComicFormat) => void;
  onClear: () => void;
}) {
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const count = countFilters(props.filters);
  useEffect(() => {
    if (!open) return;
    const onDown = (e: MouseEvent) => {
      if (!wrap.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    return () => document.removeEventListener("mousedown", onDown);
  }, [open]);
  return (
    <div
      ref={wrap}
      className="relative"
      onKeyDown={(e) => {
        if (e.key === "Escape" && open) {
          e.stopPropagation();
          setOpen(false);
          // O foco estava num controle do painel, que sai da tela: volta para o botão.
          trigger.current?.focus();
        }
      }}
    >
      <Button ref={trigger} icon={SlidersHorizontal} aria-expanded={open} aria-haspopup="dialog" onClick={() => setOpen((o) => !o)}>
        Filtrar
        {count > 0 && (
          <span className="ml-0.5 inline-flex min-w-5 items-center justify-center rounded-full bg-accent-emphasis px-1.5 text-xs text-on-emphasis">
            {count}
            <span className="sr-only"> ativos</span>
          </span>
        )}
      </Button>
      {open && (
        <div role="dialog" aria-label="Filtros" className="p-enter absolute top-full left-0 z-30 mt-1 w-80 space-y-4 rounded-lg border border-border bg-elevated p-4 shadow-overlay">
          <p className="text-sm text-muted">Clique uma vez para mostrar só esses e outra vez para esconder.</p>
          {props.allowStatus && (
            <div role="group" aria-label="Estado de leitura">
              <p className="mb-1.5 text-sm font-medium">Estado de leitura</p>
              <div className="flex flex-wrap gap-1.5">
                {(["unread", "reading", "completed"] as ReadStatus[]).map((s) => (
                  <TriChip key={s} label={STATUS_LABELS[s]} state={props.filters.statuses[s]} onClick={() => props.onToggleStatus(s)} />
                ))}
              </div>
            </div>
          )}
          {props.allowFavorites && (
            <Segmented
              label="Favoritos"
              size="sm"
              value={props.filters.favorites ?? "all"}
              onChange={(v) => props.onFavorites(v === "all" ? null : v)}
              options={[
                { value: "all", label: "Todos" },
                { value: "include", label: "Só favoritos" },
                { value: "exclude", label: "Sem favoritos" },
              ]}
            />
          )}
          <div role="group" aria-label="Tipo de arquivo">
            <p className="mb-1.5 text-sm font-medium">Tipo de arquivo</p>
            <div className="flex flex-wrap gap-1.5">
              {(Object.keys(FORMAT_LABELS) as ComicFormat[]).map((f) => (
                <TriChip key={f} label={FORMAT_LABELS[f]} state={props.filters.formats[f]} onClick={() => props.onToggleFormat(f)} />
              ))}
            </div>
          </div>
          <p className="text-xs text-muted [&_code]:whitespace-nowrap">
            Na pesquisa: <code>autor:nome</code>, <code>tag:"slice of life"</code>, <code>estado:lendo</code> e <code>-palavra</code> para esconder.
          </p>
          {count > 0 && (
            <button type="button" onClick={props.onClear} className="text-sm font-medium text-accent-fg hover:underline">
              Limpar filtros
            </button>
          )}
        </div>
      )}
    </div>
  );
}

function useDebounced<T>(value: T, ms: number): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const t = window.setTimeout(() => setV(value), ms);
    return () => window.clearTimeout(t);
  }, [value, ms]);
  return v;
}

/** Chip de três estados: ignorar → incluir → excluir. O nome acessível diz o estado. */
function TriChip({ label, state, onClick }: { label: string; state: Tri | undefined; onClick: () => void }) {
  return (
    <button
      type="button"
      aria-label={state ? `${label}, ${TRI_TEXT[state]}` : label}
      onClick={onClick}
      className={cn(
        "inline-flex h-7 items-center gap-1 rounded-full border px-3 text-sm font-medium transition-colors",
        state === "include" && "border-accent bg-accent-subtle text-accent-fg",
        state === "exclude" && "border-danger/60 bg-danger-subtle text-danger",
        !state && "border-border text-muted hover:bg-hover hover:text-fg",
      )}
    >
      {state === "include" && <Check size={13} aria-hidden />}
      {state === "exclude" && <Ban size={13} aria-hidden />}
      {label}
    </button>
  );
}

/**
 * A pesquisa de cada lista, enquanto o app está aberto: abrir um quadrinho e voltar não perde o que foi digitado.
 * Os filtros e a ordenação ficam nas configurações (`library.filters`) e sobrevivem a reiniciar.
 */
const searchMemory = new Map<string, string>();

/** Esquece as pesquisas guardadas. Para os testes. */
export function clearLibraryFilters() {
  searchMemory.clear();
}

/** Os filtros salvos que cabem nesta lista (um filtro que a lista não mostra não pode ficar preso). */
function initialFilters(saved: SavedFilters | undefined, allowStatus: boolean, allowFavorites: boolean): ChipFilters {
  if (!saved) return NO_FILTERS;
  return { statuses: allowStatus ? saved.statuses : {}, favorites: allowFavorites ? saved.favorites : null, formats: saved.formats };
}

const without = <K extends string>(map: Partial<Record<K, Tri>>, key: K): Partial<Record<K, Tri>> => {
  const next = { ...map };
  delete next[key];
  return next;
};

const toggle = <K extends string>(map: Partial<Record<K, Tri>>, key: K): Partial<Record<K, Tri>> => {
  const next = { ...map };
  const state = nextTri(map[key]);
  if (state) next[key] = state;
  else delete next[key];
  return next;
};

/** Seções da biblioteca que no celular viram abas (no desktop, itens da barra lateral). */
const TABBED = new Set(["library", "continue", "recent", "favorites"]);

export function LibraryScreen({ preset }: { preset: LibraryPreset }) {
  const { settings, update } = useSettings();
  const routeName = useNav().route.name;
  const phone = useCompact();
  const memoryKey = `${preset.title}\n${preset.collectionId ?? ""}`;
  const filterKey = preset.filterKey ?? preset.title;
  const allowStatus = preset.allowStatusFilter !== false;
  const allowFavorites = !preset.base.favoritesOnly;
  const savedFilters = settings["library.filters"];
  const [saved] = useState<SavedFilters | undefined>(() => savedFilters[filterKey]);
  const scrollRef = useRef<HTMLDivElement>(null);
  const rememberScroll = useScrollMemory<HTMLDivElement>(`library:${memoryKey}`);
  const [text, setText] = useState(() => searchMemory.get(memoryKey) ?? "");
  const [filters, setFilters] = useState<ChipFilters>(() => initialFilters(saved, allowStatus, allowFavorites));
  const defaultSort = preset.defaultSort ?? "title";
  const defaultDesc = preset.defaultDesc ?? false;
  const [localSort, setLocalSort] = useState<SortKey>(saved?.sort ?? defaultSort);
  const [localDesc, setLocalDesc] = useState(saved?.desc ?? defaultDesc);
  const [searchOpen, setSearchOpen] = useState(() => Boolean(searchMemory.get(memoryKey)));
  const [sheetOpen, setSheetOpen] = useState(false);
  const searchInput = useRef<HTMLInputElement>(null);
  // Tocar na lupa já abre o teclado.
  useEffect(() => {
    if (searchOpen && !text) searchInput.current?.focus();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- só ao abrir a pesquisa, não a cada letra
  }, [searchOpen]);
  const attachScroll = useCallback(
    (element: HTMLDivElement | null) => {
      scrollRef.current = element;
      rememberScroll(element);
    },
    [rememberScroll],
  );
  useEffect(() => {
    searchMemory.set(memoryKey, text);
  }, [memoryKey, text]);
  // Salva só quando o que esta lista guarda mudou de verdade (abrir a lista não grava nada).
  useEffect(() => {
    const record: SavedFilters = { ...filters };
    if (!preset.persistSort && localSort !== defaultSort) record.sort = localSort;
    if (!preset.persistSort && localDesc !== defaultDesc) record.desc = localDesc;
    const next = rememberFilters(savedFilters, filterKey, record);
    if (JSON.stringify(next[filterKey] ?? null) === JSON.stringify(savedFilters[filterKey] ?? null)) return;
    void update("library.filters", next);
  }, [filters, localSort, localDesc, savedFilters, filterKey, preset.persistSort, defaultSort, defaultDesc, update]);
  const sort = preset.persistSort ? settings["library.sort"] : localSort;
  const desc = preset.persistSort ? settings["library.sortDesc"] : localDesc;
  const view = settings["library.view"];
  const search = useDebounced(text, 180);

  const parsed = useMemo(() => parseLibrarySearch(search), [search]);
  const query = useMemo<LibraryQuery>(() => ({ ...buildQuery(preset.base, filters, parsed), sort, descending: desc }), [preset.base, filters, parsed, sort, desc]);
  const { data: comics, error, loading, reload } = useLibraryData(() => api.listComics(query), [JSON.stringify(query)], "comics");
  const series = useLibrarySeries();
  const data = useMemo(() => comics && mergeItems(comics, series.filter((item) => seriesMatches(item, query)), sort, desc), [comics, series, query, sort, desc]);
  const chipCount = countFilters(filters);
  const filtering = Boolean(search.trim() || chipCount);

  // Seleção múltipla (M26): só entre os itens à vista, na ordem da tela. Mudar a pesquisa ou os filtros recomeça.
  const scope = useMemo(() => JSON.stringify({ ...query, sort: undefined, descending: undefined }), [query]);
  const [picked, setPicked] = useState<{ scope: string; keys: ReadonlySet<string> }>(() => ({ scope, keys: new Set() }));
  const anchor = useRef<string | null>(null);
  const visibleKeys = useMemo(() => (data ?? []).map(itemKey), [data]);
  const selected = useMemo(() => (picked.scope === scope ? visibleOnly(picked.keys, visibleKeys) : new Set<string>()), [picked, scope, visibleKeys]);
  const visibleRef = useRef(visibleKeys);
  const selectedRef = useRef(selected);
  useEffect(() => {
    visibleRef.current = visibleKeys;
    selectedRef.current = selected;
  }, [visibleKeys, selected]);
  const change = useCallback((next: (current: ReadonlySet<string>) => Iterable<string>) => setPicked({ scope, keys: new Set(next(selectedRef.current)) }), [scope]);
  const clearSelection = useCallback(() => {
    anchor.current = null;
    setPicked({ scope, keys: new Set() });
  }, [scope]);
  const selectionApi = useMemo<SelectionApi>(
    () => ({
      active: selected.size > 0,
      isSelected: (key) => selected.has(key),
      pointer: (key, m) => {
        if (m.shiftKey) {
          const range = rangeKeys(visibleRef.current, anchor.current, key);
          change((current) => [...(m.ctrlKey || m.metaKey ? current : []), ...range]);
          if (anchor.current === null) anchor.current = key;
          return true;
        }
        if (m.ctrlKey || m.metaKey) {
          anchor.current = key;
          change((current) => toggled(current, key));
          return true;
        }
        return false;
      },
      toggle: (key, shift) => {
        if (shift && anchor.current !== null) {
          const range = rangeKeys(visibleRef.current, anchor.current, key);
          change((current) => [...current, ...range]);
          return;
        }
        anchor.current = key;
        change((current) => toggled(current, key));
      },
    }),
    [selected, change],
  );
  // Ctrl+A seleciona tudo o que está à vista; Esc limpa. Fora de campos de texto e com nenhuma janela ou menu aberto.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      if (target?.closest?.("input, textarea, select, [contenteditable='true']")) return;
      if (document.querySelector("[role='dialog'], [role='menu']")) return;
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "a") {
        if (visibleRef.current.length === 0) return;
        e.preventDefault();
        change(() => visibleRef.current);
      } else if (e.key === "Escape" && selectedRef.current.size > 0) {
        e.preventDefault();
        clearSelection();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [change, clearSelection]);
  const batchSelection = useMemo(() => (data && selected.size > 0 ? selectionOf(data, selected) : null), [data, selected]);

  const setSortValue = (value: string) => {
    const [key, dir] = value.split(":") as [SortKey, string];
    if (preset.persistSort) {
      void update("library.sort", key);
      void update("library.sortDesc", dir === "desc");
    } else {
      setLocalSort(key);
      setLocalDesc(dir === "desc");
    }
  };
  const toggleStatus = (s: ReadStatus) => setFilters((f) => ({ ...f, statuses: toggle(f.statuses, s) }));
  const toggleFormat = (format: ComicFormat) => setFilters((f) => ({ ...f, formats: toggle(f.formats, format) }));
  const setFavorites = (favorites: Tri | null) => setFilters((f) => ({ ...f, favorites }));
  const clearChips = () => setFilters(NO_FILTERS);
  const clearFilters = () => {
    setText("");
    clearChips();
  };

  const countText = data ? (filtering ? `${data.length} ${data.length === 1 ? "resultado" : "resultados"}` : itemCountLabel(data)) : undefined;
  // Com a biblioteca vazia, as ações de adicionar ficam só no estado vazio, sem repetir no cabeçalho.
  const showEmpty = data !== null && data.length === 0 && !filtering;
  const searching = Boolean(search.trim());
  const filtered = chipCount > 0;
  const sortValue = `${sort === "recentProgress" ? "opened" : sort}:${desc ? "desc" : "asc"}`;
  const headerActions = preset.headerActions ?? (showEmpty && preset.emptyActions ? undefined : <AddComicsButtons />);

  // No celular, como no design aprovado: pesquisa e "Ordenar e filtrar" viram ícones na barra de topo, e as escolhas
  // ficam numa folha. Antes eram três linhas de controles (abas, pesquisa e filtro, ordem e grade) acima das capas.
  const phoneActions = (
    <>
      {!showEmpty && (
        <>
          <IconButton
            icon={Search}
            label="Pesquisar"
            pressed={searchOpen}
            onClick={() => {
              if (searchOpen) setText("");
              setSearchOpen(!searchOpen);
            }}
          />
          <span className="relative">
            <IconButton icon={SlidersHorizontal} label={chipCount ? `Ordenar e filtrar (${chipCount} ${chipCount === 1 ? "filtro ativo" : "filtros ativos"})` : "Ordenar e filtrar"} onClick={() => setSheetOpen(true)} />
            {chipCount > 0 && (
              <span aria-hidden className="pointer-events-none absolute top-0.5 right-0.5 grid h-4 min-w-4 place-items-center rounded-full bg-accent-emphasis px-1 text-[10px] leading-none font-bold text-on-emphasis">
                {chipCount}
              </span>
            )}
          </span>
        </>
      )}
      {headerActions}
    </>
  );

  return (
    <div ref={attachScroll} className="h-full overflow-y-auto">
      <PageHeader
        title={preset.title}
        subtitle={preset.subtitle ?? countText}
        onBack={preset.onBack}
        backLabel={preset.backLabel}
        actions={phone ? phoneActions : headerActions}
      >
        {phone && TABBED.has(routeName) && <LibraryTabs current={routeName} />}
        {phone && searchOpen && (
          <div className="mt-2">
            <SearchBar
              label="Pesquisar por título, arquivo, série, autor ou tag. Aceita autor:, serie:, editora:, tag:, estado: e -palavra para excluir."
              placeholder="Pesquisar na biblioteca"
              value={text}
              onChange={setText}
              inputRef={searchInput}
            />
          </div>
        )}
        <div className={cn("flex items-center gap-2 max-desk:flex-wrap", phone && "hidden")}>
          <div className="relative min-w-40 flex-1 sm:max-w-sm">
            <Search size={15} aria-hidden className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-muted" />
            <label htmlFor="library-search" className="sr-only">
              Pesquisar por título, arquivo, série, autor ou tag. Aceita autor:, serie:, editora:, tag:, estado: e -palavra para excluir.
            </label>
            <input
              id="library-search"
              type="search"
              value={text}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape" && text) {
                  e.stopPropagation();
                  setText("");
                }
              }}
              placeholder="Pesquisar"
              className="h-8 w-full rounded-md border border-border-control bg-bg pr-8 pl-8 text-base max-desk:h-10 placeholder:text-muted focus-visible:border-accent focus-visible:outline-2 focus-visible:outline-offset-0 focus-visible:outline-accent"
            />
            {text && (
              <button
                type="button"
                aria-label="Limpar pesquisa"
                onClick={() => setText("")}
                className="absolute top-1/2 right-1.5 inline-flex size-6 -translate-y-1/2 items-center justify-center rounded text-muted hover:bg-hover hover:text-fg"
              >
                <X size={14} aria-hidden />
              </button>
            )}
          </div>
          <FilterButton
            allowStatus={allowStatus}
            allowFavorites={allowFavorites}
            filters={filters}
            onToggleStatus={toggleStatus}
            onFavorites={setFavorites}
            onToggleFormat={toggleFormat}
            onClear={clearChips}
          />
          <div className="ml-auto flex items-center gap-2 max-desk:ml-0 max-desk:w-full">
            <Select label="Ordenar" hideLabel value={sortValue} onChange={(e) => setSortValue(e.target.value)} className="w-52 max-desk:w-auto max-desk:flex-1">
              {SORT_OPTIONS.map((o) => (
                <option key={o.value} value={o.value}>
                  {o.label}
                </option>
              ))}
            </Select>
            <Segmented
              label="Modo de visualização"
              hideLabel
              compactLabels
              value={view}
              onChange={(v) => void update("library.view", v)}
              options={[
                { value: "grid", label: "Grade", icon: LayoutGrid },
                { value: "list", label: "Lista", icon: List },
              ]}
            />
          </div>
        </div>
        {chipCount > 0 && (
          <div role="group" className="mt-2 flex flex-wrap items-center gap-1.5 max-desk:mt-1.5" aria-label="Filtros ativos">
            {(Object.entries(filters.statuses) as Array<[ReadStatus, Tri]>).map(([s, state]) => (
              <ActiveChip key={s} label={activeLabel(STATUS_LABELS[s], state)} exclude={state === "exclude"} onRemove={() => setFilters((f) => ({ ...f, statuses: without(f.statuses, s) }))} />
            ))}
            {filters.favorites && <ActiveChip label={activeLabel("Favoritos", filters.favorites)} exclude={filters.favorites === "exclude"} onRemove={() => setFavorites(null)} />}
            {(Object.entries(filters.formats) as Array<[ComicFormat, Tri]>).map(([f, state]) => (
              <ActiveChip key={f} label={activeLabel(FORMAT_LABELS[f], state)} exclude={state === "exclude"} onRemove={() => setFilters((x) => ({ ...x, formats: without(x.formats, f) }))} />
            ))}
          </div>
        )}
      </PageHeader>
      {phone && (
        <Sheet open={sheetOpen} title="Ordenar e filtrar" onClose={() => setSheetOpen(false)}>
          <p id="library-sort" className="mt-2 text-sm font-medium">
            Ordenar
          </p>
          <div role="radiogroup" aria-labelledby="library-sort" className="-mx-4">
            {SORT_OPTIONS.map((o) => {
              const on = o.value === sortValue;
              return (
                <button key={o.value} type="button" role="radio" aria-checked={on} onClick={() => setSortValue(o.value)} className="flex min-h-11 w-full items-center gap-3 px-4 text-left text-base active:bg-active">
                  <span className={cn("flex-1", on && "font-semibold")}>{o.label}</span>
                  {on && <Check size={18} aria-hidden className="text-accent-fg" />}
                </button>
              );
            })}
          </div>
          <p className="mt-4 mb-2 text-sm font-medium">Exibir</p>
          <Segmented
            label="Modo de visualização"
            hideLabel
            iconsOnly
            value={view}
            onChange={(v) => void update("library.view", v)}
            options={[
              { value: "grid", label: "Grade", icon: LayoutGrid },
              { value: "list", label: "Lista", icon: List },
            ]}
          />
          <TitledHint title="Filtrar" titleClassName="mt-4 text-sm font-medium" className="text-xs text-muted">
            Um toque inclui, outro exclui, o terceiro tira o filtro.
          </TitledHint>
          {(allowStatus || allowFavorites) && (
            <ChipRow label="Estado de leitura e favoritos" className="mt-1">
              {allowStatus &&
                (["unread", "reading", "completed"] as ReadStatus[]).map((st) => (
                  <SheetChip key={st} label={STATUS_LABELS[st]} state={filters.statuses[st]} onClick={() => toggleStatus(st)} />
                ))}
              {allowFavorites && <SheetChip label="Favoritos" state={filters.favorites ?? undefined} onClick={() => setFavorites(nextTri(filters.favorites ?? undefined))} />}
            </ChipRow>
          )}
          <ChipRow label="Tipo de arquivo" className="mt-1">
            {(Object.keys(FORMAT_LABELS) as ComicFormat[]).map((f) => (
              <SheetChip key={f} label={FORMAT_LABELS[f]} state={filters.formats[f]} onClick={() => toggleFormat(f)} />
            ))}
          </ChipRow>
          {chipCount > 0 && (
            <Button variant="ghost" className="mt-3 -ml-3" onClick={clearChips}>
              Limpar filtros
            </Button>
          )}
        </Sheet>
      )}
      <div className="px-6 py-5 max-desk:px-4 max-desk:py-4">
        {error && (
          <ErrorState
            title="Não foi possível carregar a biblioteca"
            message={error}
            action={
              <Button size="sm" onClick={reload}>
                Tentar novamente
              </Button>
            }
          />
        )}
        {!data && loading && <Spinner label="Carregando…" />}
        {showEmpty && (
          <EmptyState icon={preset.emptyIcon} title={preset.emptyTitle} actions={preset.emptyActions}>
            {preset.emptyText}
          </EmptyState>
        )}
        {data && data.length === 0 && filtering && (
          <EmptyState
            icon={SearchX}
            title="Nenhum resultado encontrado"
            actions={<Button onClick={clearFilters}>{searching && filtered ? "Limpar pesquisa e filtros" : searching ? "Limpar pesquisa" : "Limpar filtros"}</Button>}
          />
        )}
        {data && data.length > 0 && (
          <SelectionContext.Provider value={selectionApi}>
            <ComicCollectionView items={data} view={view} scrollRef={scrollRef} collectionId={preset.collectionId} />
          </SelectionContext.Provider>
        )}
        {batchSelection && <BatchBar selection={batchSelection} onClear={clearSelection} />}
      </div>
    </div>
  );
}
