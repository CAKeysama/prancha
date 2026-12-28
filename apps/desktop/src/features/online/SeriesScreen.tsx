import { memo, useCallback, useEffect, useId, useMemo, useRef, useState } from "react";
import { SourceText } from "../../components/SourceText";
import { ArrowDownNarrowWide, ArrowLeftRight, ArrowUpNarrowWide, Bell, BookOpen, Check, CheckSquare, ChevronDown, CloudOff, Copy, Download, EyeOff, FolderPlus, MoreHorizontal, RefreshCw, Search, Star, X } from "lucide-react";
import { Button, IconButton } from "../../components/Button";
import { cn } from "../../components/cn";
import { ReadPrevious, ReadTicks, UnreadTicks } from "../../components/icons";
import { StateToggle } from "../../components/StateToggle";
import { ActionTile, OverflowMenu } from "../../components/Compact";
import { useCompact } from "../../app/platform";
import { TOOLTIP_DELAY_MS } from "../../components/Tooltip";
import { ErrorState, ProgressBar, Spinner } from "../../components/Feedback";
import { Checkbox } from "../../components/Form";
import { Menu, type MenuEntry } from "../../components/Menu";
import { PageHeader } from "../../components/PageHeader";
import { useToast } from "../../components/Toast";
import { useLibraryVersion } from "../../app/library-events";
import { useNav } from "../../app/navigation";
import { useScrollMemory } from "../../app/scroll-memory";
import {
  CHAPTER_STATE_LABELS,
  DOWNLOAD_STATUS_LABELS,
  READ_STATE_LABELS,
  SERIES_STATUS_LABELS,
  applyReadInfo,
  groupLabel,
  languageName,
  missingChapters,
  missingLabel,
  previousChapters,
  similarLabel,
  sortedChapters,
  type ChapterReadInfo,
  type ChapterReadState,
  type ChapterView,
  type GroupView,
  type SeriesView,
  type SimilarItem,
  type SimilarReport,
} from "@prancha/shared/domain/online";
import { formatDate } from "@prancha/shared/domain/progress";
import { ApiError, api, errorMessage } from "@prancha/shared/services/api";
import { onDownloadChanged } from "@prancha/shared/services/events";
import { useComicActions } from "../library/comic-actions";
import { searchAcrossSources } from "./ExploreScreen";
import { MigrateSource } from "./MigrateSource";
import { Fact, OnlineCover, SourceTrouble, siteAnswered } from "./parts";
import { MalSeriesFact } from "../mal/MalSeries";
import { sound } from "@prancha/shared/services/sound";
import { SeriesBookmarks } from "../reader/BookmarkList";

let requestCounter = 0;

/** Uma obra sincronizada com a fonte há menos disto abre só com o que está gravado, sem consultar a fonte. */
export const SERIES_FRESH_MS = 5 * 60 * 1000;
const syncedAt = new Map<number, number>();
/** As últimas obras abertas, para a volta do leitor mostrar a tela na hora. */
const lastViews = new Map<number, SeriesView>();
const MAX_VIEWS = 30;

/** Avisos de obra parecida dispensados nesta sessão, por obra. */
const dismissedSimilar = new Set<number>();

function remember(view: SeriesView) {
  lastViews.delete(view.id);
  lastViews.set(view.id, view);
  if (lastViews.size > MAX_VIEWS) lastViews.delete(lastViews.keys().next().value!);
}

/** Esquece o que foi guardado. Para os testes. */
export function clearSeriesMemory() {
  syncedAt.clear();
  lastViews.clear();
  dismissedSimilar.clear();
}

const ACTIVE = new Set(["queued", "running", "paused"]);
const isActive = (chapter: ChapterView) => !!chapter.download && ACTIVE.has(chapter.download.status);
/** Id provisório do download entre o clique e a resposta do backend: o botão já vira "cancelar" na hora. */
const PENDING_DOWNLOAD = -1;

function publishedDate(ms: number): string {
  return new Date(ms).toLocaleDateString("pt-BR", { dateStyle: "medium" });
}

/** Marca discreta de estado ao lado do título. Não lido não tem marca. */
function StateMark({ state }: { state: ChapterReadState }) {
  if (state === "reading")
    return (
      <span className="inline-flex shrink-0 items-center gap-1 rounded-full bg-accent-subtle px-1.5 py-px text-[11px] font-semibold text-accent-fg" data-testid="chapter-reading">
        <span className="size-1.5 rounded-full bg-accent" aria-hidden />
        {READ_STATE_LABELS.reading}
      </span>
    );
  if (state === "in_progress")
    return (
      <span className="inline-flex shrink-0 items-center rounded-full bg-attention-subtle px-1.5 py-px text-[11px] font-semibold text-attention" data-testid="chapter-in-progress">
        {READ_STATE_LABELS.in_progress}
      </span>
    );
  if (state === "read")
    return (
      <span className="inline-flex shrink-0 items-center gap-0.5 text-success" data-testid="chapter-read" title={READ_STATE_LABELS.read}>
        <ReadTicks size={15} aria-hidden />
        <span className="sr-only">{READ_STATE_LABELS.read}</span>
      </span>
    );
  return null;
}

interface RowActions {
  onSelect: (id: number, selected: boolean) => void;
  onDownload: (id: number) => void;
  onCancel: (chapterId: number, downloadId: number) => void;
  onRead: (id: number) => void;
  onSetRead: (id: number, read: boolean) => void;
  onReadPrevious: (id: number) => void;
}

const ChapterRow = memo(function ChapterRow({
  chapter,
  selected,
  busy,
  hasPrevious,
  showGroup,
  compact,
  selecting,
  actions,
}: {
  chapter: ChapterView;
  selected: boolean;
  busy: boolean;
  hasPrevious: boolean;
  showGroup: boolean;
  /** Celular: tocar abre o capítulo e as ações ficam no toque longo, para a linha mostrar só o capítulo. */
  compact: boolean;
  /** Celular com capítulos selecionados: as caixas aparecem e o toque marca ou desmarca. */
  selecting: boolean;
  actions: RowActions;
}) {
  const download = chapter.download;
  const active = isActive(chapter);
  const failed = download?.status === "failed";
  const read = chapter.readState === "read";
  const statusId = useId();
  const started = chapter.readState === "reading" || chapter.readState === "in_progress";
  const details = [
    showGroup ? groupLabel(chapter.group) : null,
    chapter.publishedAt ? publishedDate(chapter.publishedAt) : null,
    // No celular, "Disponível online" em toda linha é ruído: só aparece o que difere do normal (baixado, na biblioteca).
    compact && chapter.state === "available" ? null : CHAPTER_STATE_LABELS[chapter.state],
    started && chapter.progress ? `Página ${chapter.progress.pageIndex + 1} de ${chapter.progress.pageCount}` : null,
  ].filter(Boolean);
  const name = chapter.number ? `${chapter.number} ${chapter.title}` : chapter.title;
  const selectable = chapter.state !== "offline" && !active;
  const menuButton = useRef<HTMLButtonElement | null>(null);
  const lines = (
    <>
      <span className="flex min-w-0 items-center gap-2">
        <span className={cn("truncate", read ? "font-normal text-muted" : "font-medium")}>
          {chapter.number && <span className="mr-2 text-muted">{chapter.number}</span>}
          <SourceText>{chapter.title}</SourceText>
        </span>
        {chapter.isNew && (
          <span className="shrink-0 rounded-full border border-accent/40 px-1.5 py-px text-[11px] leading-4 font-semibold text-accent-fg" data-testid="chapter-new">
            Novo
          </span>
        )}
        <StateMark state={chapter.readState} />
      </span>
      <span className={cn("block truncate text-sm text-muted", read && "text-muted/80")}>
        <SourceText>{details.join(" · ")}</SourceText>
      </span>
    </>
  );
  const tap = selecting ? () => selectable && actions.onSelect(chapter.id, !selected) : () => actions.onRead(chapter.id);
  return (
    <li
      data-testid="chapter"
      data-read-state={chapter.readState}
      data-new={chapter.isNew || undefined}
      data-selected={(compact && selected) || undefined}
      className={cn(
        "flex items-center gap-3 border-b border-border py-2.5 last:border-b-0",
        chapter.readState === "reading" && "-mx-2 rounded-md border-transparent bg-accent-subtle px-2",
        compact && selected && "-mx-2 rounded-md border-transparent bg-accent-subtle px-2",
      )}
      onContextMenu={
        compact
          ? (e) => {
              // No Android o toque longo chega como `contextmenu`: abre as ações do capítulo numa folha.
              e.preventDefault();
              if (!selecting) menuButton.current?.click();
            }
          : undefined
      }
    >
      {compact ? (
        <>
          {selecting && selectable && <Checkbox label={`Selecionar ${chapter.title}`} hideLabel checked={selected} onChange={(on) => actions.onSelect(chapter.id, on)} />}
          <div className="min-w-0 flex-1">
            <button
              type="button"
              aria-label={selecting ? `Selecionar ${name}` : `Ler ${name}`}
              aria-describedby={statusId}
              onClick={tap}
              className="block w-full min-w-0 rounded-md py-1 text-left select-none [-webkit-touch-callout:none]"
            >
              {lines}
            </button>
            <span id={statusId} className="sr-only">
              {READ_STATE_LABELS[chapter.readState]}
              {chapter.isNew ? ", novo" : ""}
            </span>
            {active && download && (
              <div className="mt-1.5 flex items-center gap-2">
                <ProgressBar value={download.pagesTotal ? download.pagesDone / download.pagesTotal : 0} label={`Download de ${chapter.title}`} />
                <span className="shrink-0 text-xs text-muted">
                  {DOWNLOAD_STATUS_LABELS[download.status]}
                  {download.pagesTotal > 0 && ` ${download.pagesDone}/${download.pagesTotal}`}
                </span>
              </div>
            )}
            {failed && download?.error && <p className="mt-1 text-sm text-danger">{download.error}</p>}
          </div>
          <Menu
            label={`Ações de ${name}`}
            items={[
              read
                ? { label: "Marcar como não lido", icon: UnreadTicks, disabled: busy, onSelect: () => actions.onSetRead(chapter.id, false) }
                : { label: "Marcar como lido", icon: ReadTicks, disabled: busy, onSelect: () => actions.onSetRead(chapter.id, true) },
              { label: "Marcar anteriores como lidos", icon: ReadPrevious, disabled: busy || !hasPrevious, onSelect: () => actions.onReadPrevious(chapter.id) },
              ...(active && download
                ? [{ label: "Cancelar download", icon: X, onSelect: () => actions.onCancel(chapter.id, download.id) }]
                : chapter.state !== "offline"
                  ? [{ label: failed ? "Tentar baixar de novo" : "Baixar", icon: failed ? RefreshCw : Download, onSelect: () => actions.onDownload(chapter.id) }]
                  : []),
              ...(selectable ? [{ label: "Selecionar", icon: CheckSquare, onSelect: () => actions.onSelect(chapter.id, true) }] : []),
            ]}
            trigger={(p) => (
              <button
                {...p}
                ref={(el) => {
                  p.ref(el);
                  menuButton.current = el;
                }}
                type="button"
                hidden
                tabIndex={-1}
                aria-label={`Ações de ${name}`}
              />
            )}
          />
        </>
      ) : (
        <>
          {chapter.state !== "offline" && !active && <Checkbox label={`Selecionar ${chapter.title}`} hideLabel checked={selected} onChange={(on) => actions.onSelect(chapter.id, on)} />}
          <div className="min-w-0 flex-1">
            <p className="flex min-w-0 items-center gap-2">
              <span className={cn("truncate", read ? "font-normal text-muted" : "font-medium")}>
                {chapter.number && <span className="mr-2 text-muted">{chapter.number}</span>}
                <SourceText>{chapter.title}</SourceText>
              </span>
              {chapter.isNew && (
                <span className="shrink-0 rounded-full border border-accent/40 px-1.5 py-px text-[11px] leading-4 font-semibold text-accent-fg" data-testid="chapter-new">
                  Novo
                </span>
              )}
              <StateMark state={chapter.readState} />
            </p>
            <p className={cn("truncate text-sm text-muted", read && "text-muted/80")}>
              <SourceText>{details.join(" · ")}</SourceText>
            </p>
            <span id={statusId} className="sr-only">
              {READ_STATE_LABELS[chapter.readState]}
              {chapter.isNew ? ", novo" : ""}
            </span>
            {active && download && (
              <div className="mt-1.5 flex max-w-sm items-center gap-2">
                <ProgressBar value={download.pagesTotal ? download.pagesDone / download.pagesTotal : 0} label={`Download de ${chapter.title}`} />
                <span className="shrink-0 text-xs text-muted">
                  {DOWNLOAD_STATUS_LABELS[download.status]}
                  {download.pagesTotal > 0 && ` ${download.pagesDone}/${download.pagesTotal}`}
                </span>
              </div>
            )}
            {failed && download?.error && <p className="mt-1 text-sm text-danger">{download.error}</p>}
          </div>
          <div className="flex shrink-0 items-center gap-0.5" role="group" aria-label={`Ações de leitura de ${name}`}>
            {read ? (
              <IconButton icon={UnreadTicks} label="Marcar como não lido" tooltipDelay={TOOLTIP_DELAY_MS} aria-describedby={statusId} disabled={busy} onClick={() => actions.onSetRead(chapter.id, false)} />
            ) : (
              <IconButton icon={ReadTicks} label="Marcar como lido" tooltipDelay={TOOLTIP_DELAY_MS} aria-describedby={statusId} disabled={busy} onClick={() => actions.onSetRead(chapter.id, true)} />
            )}
            <IconButton
              icon={ReadPrevious}
              label="Marcar capítulos anteriores como lidos"
              tooltipDelay={TOOLTIP_DELAY_MS}
              aria-describedby={statusId}
              disabled={busy || !hasPrevious}
              onClick={() => actions.onReadPrevious(chapter.id)}
            />
            {/* O lugar do download existe mesmo sem botão: os ícones ficam alinhados em coluna na lista inteira. */}
            <span className="inline-flex size-8 items-center justify-center">
              {active && download ? (
                <IconButton icon={X} label="Cancelar download" tooltipDelay={TOOLTIP_DELAY_MS} aria-describedby={statusId} onClick={() => actions.onCancel(chapter.id, download.id)} />
              ) : chapter.state !== "offline" ? (
                <IconButton icon={failed ? RefreshCw : Download} label={failed ? "Tentar baixar de novo" : "Baixar capítulo"} tooltipDelay={TOOLTIP_DELAY_MS} aria-describedby={statusId} onClick={() => actions.onDownload(chapter.id)} />
              ) : null}
            </span>
          </div>
          <Button icon={BookOpen} onClick={() => actions.onRead(chapter.id)}>
            Ler
          </Button>
        </>
      )}
    </li>
  );
});

/** Grupos de tradução da obra: cada um aparece ou fica escondido. Esconder não apaga progresso. */
function GroupFilter({ groups, onChange }: { groups: GroupView[]; onChange: (hidden: string[]) => void }) {
  const visible = groups.filter((g) => !g.hidden && g.chapters > 0).length;
  const toggle = (group: GroupView) => {
    const hidden = groups.filter((g) => (g.name === group.name ? !g.hidden : g.hidden)).map((g) => g.name);
    onChange(hidden);
  };
  return (
    <div role="group" aria-label="Grupos de tradução" className="mb-2 flex flex-wrap items-center gap-1.5">
      <span className="mr-1 text-sm text-muted">Grupos:</span>
      {groups.map((group) => {
        const shown = !group.hidden;
        const last = shown && group.chapters > 0 && visible === 1;
        return (
          <button
            key={group.name}
            type="button"
            aria-pressed={shown}
            disabled={last}
            title={last ? "Pelo menos um grupo fica à vista" : undefined}
            onClick={() => toggle(group)}
            className={cn(
              "inline-flex h-7 items-center gap-1.5 rounded-full border px-2.5 text-sm font-medium transition-colors disabled:cursor-not-allowed",
              shown ? "border-accent-emphasis bg-accent-subtle text-accent-fg" : "border-border bg-surface text-muted line-through decoration-muted/60 hover:bg-hover hover:text-fg",
            )}
          >
            {shown ? <Check size={13} aria-hidden /> : <EyeOff size={13} aria-hidden />}
            <SourceText>{groupLabel(group.name)}</SourceText>
            <span className="text-xs font-normal opacity-80">{group.chapters}</span>
          </button>
        );
      })}
    </div>
  );
}

/** A mesma obra já guardada por outra fonte ou como arquivos (M24). Só avisa: guardar, ler e baixar seguem iguais. */
function SimilarNotice({ report, onOpen, onDismiss }: { report: SimilarReport; onOpen: (item: SimilarItem) => void; onDismiss: () => void }) {
  return (
    <div role="status" data-testid="similar-notice" className="mb-5 flex items-start gap-3 rounded-md border border-border bg-surface px-4 py-3">
      <Copy size={18} className="mt-0.5 shrink-0 text-muted" aria-hidden />
      <div className="min-w-0 flex-1">
        <p className="font-semibold">{report.inLibrary ? "Esta obra também está na biblioteca de outro jeito" : "Você já tem esta obra na biblioteca"}</p>
        <p className="mt-0.5 text-sm text-muted">
          {report.inLibrary ? "O progresso de cada uma é separado." : "Se guardar esta também, o progresso fica separado entre as duas."}
        </p>
        <ul className="mt-2 space-y-1">
          {report.items.map((item) => (
            <li key={item.kind === "series" ? `s${item.id}` : `c${item.firstId}`}>
              <button type="button" className="text-left text-sm font-medium text-accent-fg underline-offset-2 hover:underline focus-visible:underline" onClick={() => onOpen(item)}>
                {similarLabel(item)}
              </button>
              {item.kind === "series" && item.byMal && <span className="ml-1.5 text-xs text-muted">mesma obra no MyAnimeList</span>}
            </li>
          ))}
        </ul>
      </div>
      <IconButton icon={X} label="Dispensar aviso" variant="ghost" size="sm" onClick={onDismiss} />
    </div>
  );
}

export function SeriesScreen({ id }: { id: number }) {
  const nav = useNav();
  const compact = useCompact();
  const [moreInfo, setMoreInfo] = useState(false);
  const infoId = useId();
  const toast = useToast();
  const actions = useComicActions();
  const { version } = useLibraryVersion();
  const [view, setView] = useState<SeriesView | null>(() => lastViews.get(id) ?? null);
  const [fatal, setFatal] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(true);
  const scrollRef = useScrollMemory<HTMLDivElement>(`series:${id}`);
  useEffect(() => {
    if (view && view.id === id) remember(view);
  }, [view, id]);
  const [attempt, setAttempt] = useState(0);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const anySelected = selected.size > 0;
  useEffect(() => {
    // No celular, Esc e o Voltar do Android (que manda Esc quando há `data-batch-bar`) limpam a seleção.
    if (!compact || !anySelected) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setSelected(new Set());
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [compact, anySelected]);
  const [similarOf, setSimilarOf] = useState<{ id: number; report: SimilarReport } | null>(null);
  const [, setDismissals] = useState(0);
  const [migrating, setMigrating] = useState(false);
  // Consulta só o banco local; volta a olhar quando a biblioteca muda (guardar, favoritar, importar).
  useEffect(() => {
    let alive = true;
    api
      .seriesSimilar(id)
      .then((report) => alive && setSimilarOf(report ? { id, report } : null))
      .catch(() => alive && setSimilarOf(null));
    return () => {
      alive = false;
    };
  }, [id, version]);

  const readStored = useCallback(() => {
    api
      .seriesStored(id)
      .then((stored) => setView((current) => (current ? { ...stored, sourceError: current.sourceError, sourceProtected: current.sourceProtected } : stored)))
      .catch(() => undefined);
  }, [id]);

  // O que já se sabe aparece na hora, com ou sem internet. A fonte atualiza em seguida.
  useEffect(() => {
    let alive = true;
    let opened = false;
    const requestId = `series-${++requestCounter}`;
    // Sincronizada há pouco: o que está gravado já é o que a fonte disse. Tentar de novo sempre consulta.
    const recent = attempt === 0 && Date.now() - (syncedAt.get(id) ?? 0) < SERIES_FRESH_MS;
    api
      .seriesStored(id)
      .then((stored) => {
        if (!alive) return;
        // O gravado vale mais que a cópia da última visita, e menos que a resposta da fonte.
        if (!opened) setView(stored);
        if (recent) setRefreshing(false);
      })
      .catch((e: unknown) => alive && setFatal(errorMessage(e)));
    if (recent) {
      return () => {
        alive = false;
      };
    }
    api
      .seriesOpen(requestId, id)
      .then((fresh) => {
        if (!alive) return;
        opened = true;
        setView(fresh);
        if (!fresh.sourceError) {
          siteAnswered(fresh.sourceId);
          syncedAt.set(id, Date.now());
        }
      })
      .catch((e: unknown) => {
        if (alive && !(e instanceof ApiError && e.code === "extension_cancelled")) setFatal(errorMessage(e));
      })
      .finally(() => alive && setRefreshing(false));
    return () => {
      alive = false;
      void api.sourceCancel(requestId).catch(() => undefined);
    };
  }, [id, attempt]);

  // A abertura já leu o que está gravado: aqui, só as mudanças na biblioteca depois dela.
  const seenVersion = useRef(version);
  useEffect(() => {
    if (seenVersion.current === version) return;
    seenVersion.current = version;
    if (view) readStored();
    // Só quando a biblioteca muda: ler a cada mudança de `view` entraria em ciclo.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [version, readStored]);

  /** Capítulos cancelados antes de o backend devolver o id do download: o cancelamento sai assim que o id chega. */
  const cancelWhenQueued = useRef<Set<number>>(new Set());
  useEffect(() => {
    return onDownloadChanged((event) => {
      if (event.seriesId !== id) return;
      if (cancelWhenQueued.current.has(event.chapterId) && ACTIVE.has(event.status)) {
        cancelWhenQueued.current.delete(event.chapterId);
        void api.downloadCancel(event.id).catch(() => undefined);
        return;
      }
      setView((current) =>
        current && {
          ...current,
          chapters: current.chapters.map((chapter) =>
            chapter.id === event.chapterId ? { ...chapter, download: { id: event.id, status: event.status, pagesDone: event.pagesDone, pagesTotal: event.pagesTotal, error: event.error } } : chapter,
          ),
        },
      );
      if (!ACTIVE.has(event.status)) readStored();
    });
  }, [id, readStored]);

  const chapters = useMemo(() => (view ? sortedChapters(view.chapters.filter((chapter) => !chapter.hidden), view.chapterSort) : []), [view]);
  const missing = useMemo(() => missingChapters(chapters.map((chapter) => chapter.number)), [chapters]);

  const enqueueRef = useRef<(ids: number[]) => Promise<void>>(async () => undefined);
  const cancelRef = useRef<(chapterId: number, downloadId: number) => Promise<void>>(async () => undefined);
  const setChapterDownload = (ids: Set<number>, download: ChapterView["download"], only: (chapter: ChapterView) => boolean = () => true) =>
    setView((current) => current && { ...current, chapters: current.chapters.map((chapter) => (ids.has(chapter.id) && only(chapter) ? { ...chapter, download } : chapter)) });
  const enqueue = async (ids: number[]) => {
    if (ids.length === 0) return;
    // O botão vira "cancelar" no clique, sem esperar a fila responder.
    const asked = new Set(ids);
    setChapterDownload(asked, { id: PENDING_DOWNLOAD, status: "queued", pagesDone: 0, pagesTotal: 0, error: null }, (chapter) => chapter.state !== "offline" && !isActive(chapter));
    try {
      await api.downloadsEnqueue(ids);
      setSelected(new Set());
    } catch (e) {
      toast.error("Não foi possível iniciar o download", errorMessage(e));
    }
    try {
      const stored = await api.seriesStored(id);
      setView((current) => (current ? { ...stored, sourceError: current.sourceError, sourceProtected: current.sourceProtected } : stored));
      // Cancelado enquanto o pedido ia ao backend e o aviso da fila não chegou: cancela pelo que ficou gravado.
      for (const chapter of stored.chapters) {
        if (!asked.has(chapter.id) || !cancelWhenQueued.current.delete(chapter.id)) continue;
        if (chapter.download && ACTIVE.has(chapter.download.status)) {
          await api.downloadCancel(chapter.download.id).catch(() => undefined);
          readStored();
        }
      }
    } catch {
      // A próxima leitura da obra corrige a tela.
    }
    for (const chapter of ids) cancelWhenQueued.current.delete(chapter);
  };
  const cancel = async (chapterId: number, downloadId: number) => {
    if (downloadId === PENDING_DOWNLOAD) {
      // O download ainda não tem id: a linha volta ao normal já, e o cancelamento sai quando o id chegar.
      cancelWhenQueued.current.add(chapterId);
      setChapterDownload(new Set([chapterId]), { id: PENDING_DOWNLOAD, status: "cancelled", pagesDone: 0, pagesTotal: 0, error: null });
      return;
    }
    try {
      await api.downloadCancel(downloadId);
    } catch (e) {
      toast.error("Não foi possível cancelar", errorMessage(e));
    }
  };
  useEffect(() => {
    enqueueRef.current = enqueue;
    cancelRef.current = cancel;
  });
  const toggleFollowing = async () => {
    if (!view) return;
    const following = !view.following;
    setView((current) => current && { ...current, following });
    try {
      const after = await api.seriesSetFollowing(id, following);
      if (after.following) sound.play("confirm");
      setView((current) => current && { ...current, following: after.following });
    } catch (e) {
      setView((current) => current && { ...current, following: !following });
      toast.error("Não foi possível alterar o acompanhamento", errorMessage(e));
    }
  };

  // Marcações manuais: a lista muda na hora, e a resposta do backend confirma. Enquanto a gravação de um capítulo
  // não volta, os botões dele ficam desligados, para cliques repetidos não se cruzarem.
  const [busy, setBusy] = useState<ReadonlySet<number>>(new Set());
  const busyRef = useRef(new Set<number>());
  const apply = useCallback((infos: ChapterReadInfo[]) => setView((current) => current && { ...current, chapters: applyReadInfo(current.chapters, infos) }), []);
  const changeStates = useCallback(
    async (ids: number[], predicted: (chapter: ChapterView) => ChapterReadInfo, save: () => Promise<ChapterReadInfo[]>) => {
      if (ids.length === 0 || ids.some((chapter) => busyRef.current.has(chapter))) return;
      for (const chapter of ids) busyRef.current.add(chapter);
      setBusy(new Set(busyRef.current));
      setView((current) => {
        if (!current) return current;
        const wanted = new Set(ids);
        return { ...current, chapters: applyReadInfo(current.chapters, current.chapters.filter((chapter) => wanted.has(chapter.id)).map(predicted)) };
      });
      try {
        apply(await save());
      } catch (e) {
        toast.error("Não foi possível alterar o estado de leitura", errorMessage(e));
        readStored();
      } finally {
        for (const chapter of ids) busyRef.current.delete(chapter);
        setBusy(new Set(busyRef.current));
      }
    },
    [apply, toast, readStored],
  );
  const markedRead = (chapter: ChapterView): ChapterReadInfo => ({ id: chapter.id, seriesId: id, readState: "read", isNew: false, completedAt: chapter.completedAt ?? Date.now() });
  const markedUnread = (chapter: ChapterView): ChapterReadInfo => ({ id: chapter.id, seriesId: id, readState: "unread", isNew: chapter.isNew, completedAt: null });
  const chaptersRef = useRef<ChapterView[]>([]);
  useEffect(() => {
    chaptersRef.current = view?.chapters ?? [];
  });
  const rowActions = useMemo<RowActions>(
    () => ({
      onSelect: (chapter, on) =>
        setSelected((current) => {
          const next = new Set(current);
          if (on) next.add(chapter);
          else next.delete(chapter);
          return next;
        }),
      onDownload: (chapter) => void enqueueRef.current([chapter]),
      onCancel: (chapter, downloadId) => void cancelRef.current(chapter, downloadId),
      onRead: (chapter) => nav.navigate({ name: "chapter", id: chapter }),
      onSetRead: (chapter, read) => void changeStates([chapter], read ? markedRead : markedUnread, () => api.chaptersSetRead([chapter], read)),
      onReadPrevious: (chapter) => {
        const before = previousChapters(chaptersRef.current, chapter).map((item) => item.id);
        void changeStates(before, markedRead, () => api.chaptersMarkPreviousRead(chapter));
      },
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [changeStates, nav],
  );
  const toggleFavorite = async () => {
    if (!view) return;
    setView({ ...view, favorite: !view.favorite });
    await actions.toggleSeriesFavorite(view);
  };
  const setHiddenGroups = async (hidden: string[]) => {
    try {
      const stored = await api.seriesSetHiddenGroups(id, hidden);
      setView((current) => current && { ...stored, sourceError: current.sourceError, sourceProtected: current.sourceProtected });
      setSelected(new Set());
    } catch (e) {
      toast.error("Não foi possível mudar os grupos", errorMessage(e));
    }
  };
  const toggleSort = async () => {
    if (!view) return;
    const sort = view.chapterSort === "asc" ? "desc" : "asc";
    setView({ ...view, chapterSort: sort });
    await api.seriesSetChapterSort(id, sort).catch(() => undefined);
  };

  if (fatal) {
    return (
      <div className="h-full overflow-y-auto">
        <PageHeader title={view?.title ?? "Obra"} onBack={nav.back} />
        <div className="p-6">
          <ErrorState
            title="Não foi possível abrir esta obra"
            message={fatal}
            action={
              <Button
                onClick={() => {
                  setFatal(null);
                  setRefreshing(true);
                  setAttempt((n) => n + 1);
                }}
              >
                Tentar de novo
              </Button>
            }
          />
        </div>
      </div>
    );
  }
  if (!view) {
    return (
      <div className="p-6">
        <Spinner label="Carregando…" />
      </div>
    );
  }

  const firstOrder = chapters.reduce((low, chapter) => Math.min(low, chapter.order), Infinity);
  const downloadable = chapters.filter((chapter) => chapter.state !== "offline" && !isActive(chapter));
  const SortIcon = view.chapterSort === "asc" ? ArrowUpNarrowWide : ArrowDownNarrowWide;
  const { resume } = view;
  const retry = () => {
    setRefreshing(true);
    setAttempt((n) => n + 1);
  };
  const similar = similarOf?.id === id ? similarOf.report : null;
  const openSimilar = (item: SimilarItem) => nav.navigate(item.kind === "series" ? { name: "series", id: item.id } : { name: "comic", id: item.firstId });
  const dismissSimilar = () => {
    dismissedSimilar.add(id);
    setDismissals((n) => n + 1);
  };
  const searchElsewhere = () => {
    searchAcrossSources(view.title);
    nav.navigate({ name: "explore" });
  };
  const selecting = compact && selected.size > 0;
  const readLabel = view.readStatus === "reading" ? "Continuar" : view.readStatus === "completed" ? "Ler novamente" : "Começar a ler";
  const menuItems: MenuEntry[] = [
    {
      label: "Procurar em outras fontes",
      icon: Search,
      onSelect: searchElsewhere,
    },
    { label: "Trocar de fonte", icon: ArrowLeftRight, onSelect: () => setMigrating(true) },
    { kind: "separator" },
    ...actions.seriesMenu(view, { inDetails: true }),
  ];
  return (
    <div ref={scrollRef} className="h-full overflow-y-auto">
      <PageHeader
        title={view.title}
        onBack={nav.back}
        actions={
          compact ? (
            // No celular o topo fica só com o ⋮; as ações vão para baixo da capa, como no design aprovado.
            <OverflowMenu label={`Mais ações para ${view.title}`} items={menuItems} />
          ) : (
            <>
              <StateToggle icon={Star} motion="pop" active={view.favorite} activeText="Favorito" inactiveText="Favoritar" onToggle={() => void toggleFavorite()} testId="series-favorite" />
              <Button icon={FolderPlus} onClick={() => actions.seriesCollections(view.id)}>
                Coleções
              </Button>
              <StateToggle icon={Bell} motion="ring" active={view.following} activeText="Acompanhando" inactiveText="Acompanhar" onToggle={() => void toggleFollowing()} testId="series-follow" />
              {resume && (
                <Button variant="primary" icon={BookOpen} onClick={() => nav.navigate({ name: "chapter", id: resume.chapterId })}>
                  {readLabel}
                </Button>
              )}
              <Menu
                label={`Ações para ${view.title}`}
                items={menuItems}
                trigger={(p) => <IconButton {...p} icon={MoreHorizontal} label={`Mais ações para ${view.title}`} />}
              />
            </>
          )
        }
      />
      <div className="mx-auto max-w-5xl px-6 py-6 max-desk:px-4">
        {view.sourceError && (
          <div role="alert" className="mb-5 flex items-start gap-3 rounded-md border border-border bg-surface px-4 py-3">
            <CloudOff size={18} className="mt-0.5 shrink-0 text-muted" aria-hidden />
            <div className="min-w-0 flex-1">
              <p className="font-semibold">A fonte não respondeu</p>
              <SourceTrouble message={view.sourceError} site={view.sourceProtected ? { seriesId: view.id } : undefined} sourceId={view.sourceId} onRetry={retry} retrying={refreshing} elsewhere={searchElsewhere}>
                {(text, actions) => (
                  <>
                    <p className="mt-0.5 mb-3 text-sm text-muted">{text} O que está aqui é o último conhecido, e os capítulos da biblioteca abrem normalmente.</p>
                    {actions}
                  </>
                )}
              </SourceTrouble>
            </div>
          </div>
        )}
        {similar && similar.items.length > 0 && !dismissedSimilar.has(id) && <SimilarNotice report={similar} onOpen={openSimilar} onDismiss={dismissSimilar} />}
        <div className="flex gap-8 max-md:flex-col">
          <div className="w-56 shrink-0 max-md:mx-auto max-md:w-44">
            <OnlineCover series={view} eager />
          </div>
          <div className="min-w-0 flex-1">
            {compact && (
              <div className="mb-4 space-y-3">
                {view.status && (
                  <p className="text-center text-sm text-muted" data-testid="series-status">
                    {SERIES_STATUS_LABELS[view.status] ?? view.status}
                  </p>
                )}
                <div role="group" aria-label={`Ações para ${view.title}`} className="flex gap-2">
                  <StateToggle tile icon={Star} motion="pop" active={view.favorite} activeText="Favorito" inactiveText="Favoritar" onToggle={() => void toggleFavorite()} testId="series-favorite" />
                  <ActionTile icon={FolderPlus} label="Coleções" iconClassName="text-muted" onClick={() => actions.seriesCollections(view.id)} />
                  <StateToggle tile icon={Bell} motion="ring" active={view.following} activeText="Acompanhando" inactiveText="Acompanhar" onToggle={() => void toggleFollowing()} testId="series-follow" />
                </div>
                {resume && (
                  <Button variant="primary" icon={BookOpen} className="w-full" onClick={() => nav.navigate({ name: "chapter", id: resume.chapterId })}>
                    {readLabel}
                  </Button>
                )}
              </div>
            )}
            {view.summary && (
              <p className={cn("mb-3 whitespace-pre-line", compact && !moreInfo && "mb-1 line-clamp-3")}>
                <SourceText>{view.summary}</SourceText>
              </p>
            )}
            {compact && (
              // No celular a sinopse fica em três linhas e os dados da obra ficam atrás de "Ver mais"; a situação, que
              // importa mais, fica à vista em cima dos botões.
              <button
                type="button"
                aria-expanded={moreInfo}
                aria-controls={infoId}
                onClick={() => setMoreInfo((open) => !open)}
                className="-ml-1 inline-flex h-9 items-center gap-1 rounded-md px-1 text-sm font-medium text-accent-fg active:bg-active"
              >
                {moreInfo ? "Ver menos" : "Ver mais"}
                <ChevronDown size={16} aria-hidden className={cn("transition-transform", moreInfo && "rotate-180")} />
              </button>
            )}
            <dl id={infoId} hidden={compact && !moreInfo}>
              {view.author && <Fact label="Autoria">
                  <SourceText>{view.author}</SourceText>
                </Fact>}
              {view.status && !compact && <Fact label="Situação">{SERIES_STATUS_LABELS[view.status] ?? view.status}</Fact>}
              {view.genres.length > 0 && <Fact label="Gêneros">
                  <SourceText>{view.genres.join(", ")}</SourceText>
                </Fact>}
              <Fact label="Fonte">{view.sourceName ?? "Fonte não instalada"}</Fact>
              {view.language && <Fact label="Idioma">{languageName(view.language)}</Fact>}
              {view.lastCheckedAt && <Fact label="Última consulta">{formatDate(view.lastCheckedAt)}</Fact>}
              <MalSeriesFact seriesId={view.id} title={view.title} />
            </dl>
            <SeriesBookmarks seriesId={view.id} version={version} />

            <div className="mt-6 mb-1 flex flex-wrap items-center gap-2" data-batch-bar={selecting || undefined}>
              {selecting && <IconButton icon={X} label="Limpar seleção" onClick={() => setSelected(new Set())} className="-ml-2" />}
              <h2 className="flex-1 text-base font-semibold">
                {selecting ? `${selected.size} ${selected.size === 1 ? "selecionado" : "selecionados"}` : "Capítulos"}
                {refreshing && <Spinner size={14} className="ml-2 align-middle" />}
              </h2>
              {compact ? (
                <IconButton icon={SortIcon} label={view.chapterSort === "asc" ? "Do primeiro ao último" : "Do último ao primeiro"} onClick={() => void toggleSort()} />
              ) : (
                <Button size="sm" variant="ghost" icon={SortIcon} onClick={() => void toggleSort()}>
                  {view.chapterSort === "asc" ? "Do primeiro ao último" : "Do último ao primeiro"}
                </Button>
              )}
              {downloadable.length > 0 && (
                <span className="relative inline-flex">
                  <IconButton
                    icon={Download}
                    label={selected.size > 0 ? `Baixar ${selected.size} ${selected.size === 1 ? "capítulo selecionado" : "capítulos selecionados"}` : "Baixar todos os capítulos"}
                    tooltipDelay={TOOLTIP_DELAY_MS}
                    variant="secondary"
                    size="sm"
                    onClick={() => void enqueue(selected.size > 0 ? [...selected] : downloadable.map((chapter) => chapter.id))}
                  />
                  {selected.size > 0 && (
                    <span className="pointer-events-none absolute -top-1.5 -right-1.5 min-w-4 rounded-full bg-accent-emphasis px-1 text-center text-[10px] leading-4 font-semibold text-on-emphasis" aria-hidden>
                      {selected.size}
                    </span>
                  )}
                </span>
              )}
            </div>
            {view.groups.length > 0 && <GroupFilter groups={view.groups} onChange={(hidden) => void setHiddenGroups(hidden)} />}
            {missing.count > 0 && (
              <p className="mb-1 text-sm text-muted" data-testid="missing-chapters">
                {missingLabel(missing)}
              </p>
            )}
            {chapters.length === 0 && refreshing && (
              <div className="flex flex-col gap-2 py-2" aria-hidden>
                {Array.from({ length: 6 }, (_, i) => (
                  <div key={i} className="p-skeleton h-11 rounded-md bg-elevated" />
                ))}
              </div>
            )}
            {chapters.length === 0 && !refreshing && <p className="py-3 text-sm text-muted">Nenhum capítulo disponível.</p>}
            <ul>
              {chapters.map((chapter) => (
                <ChapterRow
                  key={chapter.id}
                  chapter={chapter}
                  selected={selected.has(chapter.id)}
                  busy={busy.has(chapter.id)}
                  hasPrevious={chapter.order > firstOrder}
                  showGroup={view.groups.length > 0}
                  compact={compact}
                  selecting={selecting}
                  actions={rowActions}
                />
              ))}
            </ul>
          </div>
        </div>
      </div>
      {migrating && <MigrateSource series={view} onClose={() => setMigrating(false)} />}
    </div>
  );
}
