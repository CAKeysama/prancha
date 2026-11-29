import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Check, LayoutGrid, List, Search, SearchX, SlidersHorizontal, X } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { Button, IconButton } from "../../components/Button";
import { Chip as FilterChip, ChipRow, SearchBar, Sheet } from "../../components/Compact";
import { EmptyState, ErrorState, Spinner } from "../../components/Feedback";
import { Checkbox, Segmented, Select } from "../../components/Form";
import { PageHeader } from "../../components/PageHeader";
import { cn } from "../../components/cn";
import { itemCountLabel, mergeItems, seriesMatches } from "@prancha/shared/domain/library-items";
import { STATUS_LABELS } from "@prancha/shared/domain/progress";
import { FORMAT_LABELS, type ComicFormat, type LibraryQuery, type ReadStatus, type SortKey } from "@prancha/shared/domain/types";
import { api } from "@prancha/shared/services/api";
import { useLibraryData } from "../../app/library-events";
import { useSettings } from "../../app/settings-context";
import { useScrollMemory } from "../../app/scroll-memory";
import { AddComicsButtons } from "./AddComicsButtons";
import { LibraryTabs } from "../../app/MobileNav";
import { useNav } from "../../app/navigation";
import { useCompact } from "../../app/platform";
import { ComicCollectionView } from "./ComicCollectionView";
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

function ActiveChip({ label, onRemove }: { label: string; onRemove: () => void }) {
  return (
    <span className="inline-flex h-6 items-center gap-1 rounded-full border border-accent/50 bg-accent-subtle pr-1 pl-2.5 text-sm text-accent-fg">
      {label}
      <button type="button" onClick={onRemove} aria-label={`Limpar filtro ${label}`} className="inline-flex size-6 items-center justify-center rounded-full hover:bg-hover">
        <X size={12} aria-hidden />
      </button>
    </span>
  );
}

/** Filtros ficam um nível abaixo (revelação progressiva); o botão mostra quantos estão ativos. */
function FilterButton(props: {
  count: number;
  allowStatus: boolean;
  allowFavorites: boolean;
  statuses: ReadStatus[];
  onToggleStatus: (s: ReadStatus) => void;
  favoritesOnly: boolean;
  onFavorites: (v: boolean) => void;
  format: ComicFormat | "";
  onFormat: (f: ComicFormat | "") => void;
  onClear: () => void;
}) {
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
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
        {props.count > 0 && (
          <span className="ml-0.5 inline-flex min-w-5 items-center justify-center rounded-full bg-accent-emphasis px-1.5 text-xs text-on-emphasis">
            {props.count}
            <span className="sr-only"> ativos</span>
          </span>
        )}
      </Button>
      {open && (
        <div role="dialog" aria-label="Filtros" className="p-enter absolute top-full left-0 z-30 mt-1 w-72 space-y-4 rounded-lg border border-border bg-elevated p-4 shadow-overlay">
          {props.allowStatus && (
            <div role="group" aria-label="Estado de leitura">
              <p className="mb-1.5 text-sm font-medium">Estado de leitura</p>
              <div className="flex flex-wrap gap-1.5">
                {(["unread", "reading", "completed"] as ReadStatus[]).map((s) => (
                  <Chip key={s} pressed={props.statuses.includes(s)} onClick={() => props.onToggleStatus(s)}>
                    {STATUS_LABELS[s]}
                  </Chip>
                ))}
              </div>
            </div>
          )}
          {props.allowFavorites && (
            <Checkbox label="Somente favoritos" checked={props.favoritesOnly} onChange={props.onFavorites} />
          )}
          <Select label="Tipo de arquivo" value={props.format} onChange={(e) => props.onFormat(e.target.value as ComicFormat | "")}>
            <option value="">Todos os tipos</option>
            {(Object.keys(FORMAT_LABELS) as ComicFormat[]).map((f) => (
              <option key={f} value={f}>
                {FORMAT_LABELS[f]}
              </option>
            ))}
          </Select>
          {props.count > 0 && (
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

function Chip({ pressed, onClick, children }: { pressed: boolean; onClick: () => void; children: ReactNode }) {
  return (
    <button
      type="button"
      aria-pressed={pressed}
      onClick={onClick}
      className={cn(
        "inline-flex h-7 items-center gap-1 rounded-full border px-3 text-sm font-medium transition-colors",
        pressed ? "border-accent bg-accent-subtle text-accent-fg" : "border-border text-muted hover:bg-hover hover:text-fg",
      )}
    >
      {children}
    </button>
  );
}

interface Filters {
  text: string;
  statuses: ReadStatus[];
  format: ComicFormat | "";
  favoritesOnly: boolean;
  localSort?: SortKey;
  localDesc?: boolean;
}

/** Os filtros de cada lista, enquanto o app está aberto: abrir um quadrinho e voltar não perde a pesquisa. */
const filterMemory = new Map<string, Filters>();

/** Esquece os filtros guardados. Para os testes. */
export function clearLibraryFilters() {
  filterMemory.clear();
}

/** Seções da biblioteca que no celular viram abas (no desktop, itens da barra lateral). */
const TABBED = new Set(["library", "continue", "recent", "favorites"]);

export function LibraryScreen({ preset }: { preset: LibraryPreset }) {
  const { settings, update } = useSettings();
  const routeName = useNav().route.name;
  const phone = useCompact();
  const memoryKey = `${preset.title}\n${preset.collectionId ?? ""}`;
  const [remembered] = useState<Filters | undefined>(() => filterMemory.get(memoryKey));
  const scrollRef = useRef<HTMLDivElement>(null);
  const rememberScroll = useScrollMemory<HTMLDivElement>(`library:${memoryKey}`);
  const [text, setText] = useState(remembered?.text ?? "");
  const [statuses, setStatuses] = useState<ReadStatus[]>(remembered?.statuses ?? []);
  const [format, setFormat] = useState<ComicFormat | "">(remembered?.format ?? "");
  const [favoritesOnly, setFavoritesOnly] = useState(remembered?.favoritesOnly ?? false);
  const [localSort, setLocalSort] = useState<SortKey>(remembered?.localSort ?? preset.defaultSort ?? "title");
  const [localDesc, setLocalDesc] = useState(remembered?.localDesc ?? preset.defaultDesc ?? false);
  const [searchOpen, setSearchOpen] = useState(Boolean(remembered?.text));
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
    filterMemory.set(memoryKey, { text, statuses, format, favoritesOnly, localSort, localDesc });
  }, [memoryKey, text, statuses, format, favoritesOnly, localSort, localDesc]);
  const sort = preset.persistSort ? settings["library.sort"] : localSort;
  const desc = preset.persistSort ? settings["library.sortDesc"] : localDesc;
  const view = settings["library.view"];
  const search = useDebounced(text, 180);

  const query = useMemo<LibraryQuery>(
    () => ({
      ...preset.base,
      text: search.trim() || undefined,
      statuses: statuses.length ? statuses : preset.base.statuses,
      formats: format ? [format] : undefined,
      favoritesOnly: favoritesOnly || preset.base.favoritesOnly,
      sort,
      descending: desc,
    }),
    [preset.base, search, statuses, format, favoritesOnly, sort, desc],
  );
  const { data: comics, error, loading, reload } = useLibraryData(() => api.listComics(query), [JSON.stringify(query)], "comics");
  const series = useLibrarySeries();
  const data = useMemo(() => comics && mergeItems(comics, series.filter((item) => seriesMatches(item, query)), sort, desc), [comics, series, query, sort, desc]);
  const filtering = Boolean(search.trim() || statuses.length || format || favoritesOnly);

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
  const toggleStatus = (s: ReadStatus) => setStatuses((v) => (v.includes(s) ? v.filter((x) => x !== s) : [...v, s]));
  const clearChips = () => {
    setStatuses([]);
    setFormat("");
    setFavoritesOnly(false);
  };
  const clearFilters = () => {
    setText("");
    clearChips();
  };

  const countText = data ? (filtering ? `${data.length} ${data.length === 1 ? "resultado" : "resultados"}` : itemCountLabel(data)) : undefined;
  // Com a biblioteca vazia, as ações de adicionar ficam só no estado vazio, sem repetir no cabeçalho.
  const showEmpty = data !== null && data.length === 0 && !filtering;
  const searching = Boolean(search.trim());
  const filtered = Boolean(statuses.length || format || favoritesOnly);
  const filterCount = statuses.length + (format ? 1 : 0) + (favoritesOnly ? 1 : 0);
  const sortValue = `${sort === "recentProgress" ? "opened" : sort}:${desc ? "desc" : "asc"}`;
  const allowStatus = preset.allowStatusFilter !== false;
  const allowFavorites = !preset.base.favoritesOnly;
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
            <IconButton icon={SlidersHorizontal} label={filterCount ? `Ordenar e filtrar (${filterCount} ${filterCount === 1 ? "filtro ativo" : "filtros ativos"})` : "Ordenar e filtrar"} onClick={() => setSheetOpen(true)} />
            {filterCount > 0 && (
              <span aria-hidden className="pointer-events-none absolute top-0.5 right-0.5 grid h-4 min-w-4 place-items-center rounded-full bg-accent-emphasis px-1 text-[10px] leading-none font-bold text-on-emphasis">
                {filterCount}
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
            <SearchBar label="Pesquisar por título, arquivo, série, autor ou tag" placeholder="Pesquisar na biblioteca" value={text} onChange={setText} inputRef={searchInput} />
          </div>
        )}
        {!phone && (
          <div className="flex items-center gap-2 max-desk:flex-wrap">
            <div className="relative min-w-40 flex-1 sm:max-w-sm">
              <Search size={15} aria-hidden className="pointer-events-none absolute top-1/2 left-2.5 -translate-y-1/2 text-muted" />
              <label htmlFor="library-search" className="sr-only">
                Pesquisar por título, arquivo, série, autor ou tag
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
              count={filterCount}
              allowStatus={allowStatus}
              allowFavorites={allowFavorites}
              statuses={statuses}
              onToggleStatus={toggleStatus}
              favoritesOnly={favoritesOnly}
              onFavorites={setFavoritesOnly}
              format={format}
              onFormat={setFormat}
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
        )}
        {(statuses.length > 0 || format || favoritesOnly) && (
          <div role="group" className="mt-2 flex flex-wrap items-center gap-1.5 max-desk:mt-1.5" aria-label="Filtros ativos">
            {statuses.map((s) => (
              <ActiveChip key={s} label={STATUS_LABELS[s]} onRemove={() => toggleStatus(s)} />
            ))}
            {favoritesOnly && <ActiveChip label="Favoritos" onRemove={() => setFavoritesOnly(false)} />}
            {format && <ActiveChip label={FORMAT_LABELS[format]} onRemove={() => setFormat("")} />}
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
            value={view}
            onChange={(v) => void update("library.view", v)}
            options={[
              { value: "grid", label: "Grade", icon: LayoutGrid },
              { value: "list", label: "Lista", icon: List },
            ]}
          />
          <p className="mt-4 text-sm font-medium">Filtrar</p>
          {(allowStatus || allowFavorites) && (
            <ChipRow label="Estado de leitura e favoritos" className="mt-1">
              {allowStatus &&
                (["unread", "reading", "completed"] as ReadStatus[]).map((st) => (
                  <FilterChip key={st} selected={statuses.includes(st)} onClick={() => toggleStatus(st)}>
                    {STATUS_LABELS[st]}
                  </FilterChip>
                ))}
              {allowFavorites && (
                <FilterChip selected={favoritesOnly} onClick={() => setFavoritesOnly(!favoritesOnly)}>
                  Favoritos
                </FilterChip>
              )}
            </ChipRow>
          )}
          <ChipRow label="Tipo de arquivo" className="mt-1">
            <FilterChip selected={!format} onClick={() => setFormat("")}>
              Todos os tipos
            </FilterChip>
            {(Object.keys(FORMAT_LABELS) as ComicFormat[]).map((f) => (
              <FilterChip key={f} selected={format === f} onClick={() => setFormat(format === f ? "" : f)}>
                {FORMAT_LABELS[f]}
              </FilterChip>
            ))}
          </ChipRow>
          {filterCount > 0 && (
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
        {data && data.length > 0 && <ComicCollectionView items={data} view={view} scrollRef={scrollRef} collectionId={preset.collectionId} />}
      </div>
    </div>
  );
}
