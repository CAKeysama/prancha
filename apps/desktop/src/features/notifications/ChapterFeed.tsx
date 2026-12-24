// Novidades (M21): em Notificações › Capítulos novos, os capítulos que chegaram nas obras da biblioteca, por dia,
// com ler, marcar como lido e baixar na própria linha. J e K andam pela lista; Enter abre.

import { SourceText } from "../../components/SourceText";
import { useCallback, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { BookOpen, Download, Newspaper, RefreshCw, X } from "lucide-react";
import { useNav } from "../../app/navigation";
import { useLibraryVersion } from "../../app/library-events";
import { Button, IconButton } from "../../components/Button";
import { EmptyState, ErrorState, Spinner } from "../../components/Feedback";
import { ReadTicks, UnreadTicks } from "../../components/icons";
import { TOOLTIP_DELAY_MS } from "../../components/Tooltip";
import { useToast } from "../../components/Toast";
import { cn } from "../../components/cn";
import { FEED_EMPTY, chapterName, groupByDay, type FeedItem, type FeedState } from "@prancha/shared/domain/chapter-feed";
import { DOWNLOAD_STATUS_LABELS, groupLabel, type ChapterView } from "@prancha/shared/domain/online";
import { api, errorMessage } from "@prancha/shared/services/api";
import { onDownloadChanged } from "@prancha/shared/services/events";
import { OnlineCover } from "../online/parts";

const PAGE = 60;
const ACTIVE = new Set(["queued", "running", "paused"]);
const isActive = (chapter: ChapterView) => !!chapter.download && ACTIVE.has(chapter.download.status);
const time = (at: number) => new Date(at).toLocaleTimeString("pt-BR", { hour: "2-digit", minute: "2-digit" });

function FeedRow({ item, busy, onRead, onSetRead, onDownload, onCancel, onOpenSeries }: {
  item: FeedItem;
  busy: boolean;
  onRead: () => void;
  onSetRead: (read: boolean) => void;
  onDownload: () => void;
  onCancel: (downloadId: number) => void;
  onOpenSeries: () => void;
}) {
  const { chapter } = item;
  const read = chapter.readState === "read";
  const active = isActive(chapter);
  const failed = chapter.download?.status === "failed";
  const name = chapterName(chapter);
  const details = [chapter.group ? groupLabel(chapter.group) : null, item.sourceName, time(item.seenAt)].filter(Boolean);
  return (
    <li data-testid="feed-chapter" data-read-state={chapter.readState} className="flex items-center gap-3 border-b border-border px-3 py-2 last:border-b-0">
      <button type="button" className="w-9 shrink-0 rounded" onClick={onOpenSeries} aria-label={`Abrir ${item.seriesTitle}`} tabIndex={-1}>
        <OnlineCover series={{ id: item.seriesId, title: item.seriesTitle, hasCover: item.seriesHasCover }} className="rounded" />
      </button>
      <button type="button" data-feed-row className="min-w-0 flex-1 rounded-md py-0.5 text-left" onClick={onRead} aria-label={`Ler ${item.seriesTitle}, ${name}`}>
        <p className="truncate text-sm text-muted">{item.seriesTitle}</p>
        <p className={cn("truncate font-semibold", read && "font-normal text-muted")}>
          <SourceText>{name}</SourceText>
        </p>
        <p className="truncate text-xs text-muted">
          {details.join(" · ")}
          {active && chapter.download && ` · ${DOWNLOAD_STATUS_LABELS[chapter.download.status]}`}
          {chapter.state === "offline" && " · Na biblioteca"}
        </p>
      </button>
      <div className="flex shrink-0 items-center gap-0.5">
        {read ? (
          <IconButton icon={UnreadTicks} label={`Marcar ${name} como não lido`} tooltipDelay={TOOLTIP_DELAY_MS} disabled={busy} onClick={() => onSetRead(false)} />
        ) : (
          <IconButton icon={ReadTicks} label={`Marcar ${name} como lido`} tooltipDelay={TOOLTIP_DELAY_MS} disabled={busy} onClick={() => onSetRead(true)} />
        )}
        <span className="inline-flex size-8 items-center justify-center">
          {active && chapter.download ? (
            <IconButton icon={X} label={`Cancelar download de ${name}`} tooltipDelay={TOOLTIP_DELAY_MS} onClick={() => onCancel(chapter.download!.id)} />
          ) : chapter.state !== "offline" ? (
            <IconButton icon={failed ? RefreshCw : Download} label={`${failed ? "Tentar baixar de novo" : "Baixar"} ${name}`} tooltipDelay={TOOLTIP_DELAY_MS} onClick={onDownload} />
          ) : null}
        </span>
        <Button size="sm" icon={BookOpen} onClick={onRead} tabIndex={-1}>
          Ler
        </Button>
      </div>
    </li>
  );
}

export function ChapterFeed({ state }: { state: FeedState }) {
  const nav = useNav();
  const toast = useToast();
  const { version } = useLibraryVersion();
  const [items, setItems] = useState<FeedItem[] | null>(null);
  const [cursor, setCursor] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [busy, setBusy] = useState<ReadonlySet<number>>(new Set());
  const [now] = useState(() => Date.now());
  const shown = useRef(PAGE);

  // Primeira página a cada filtro; quando a biblioteca muda, relê o que já estava aberto, do mesmo tamanho.
  useEffect(() => {
    let alive = true;
    api
      .chapterFeed({ state, limit: shown.current })
      .then((page) => {
        if (!alive) return;
        setItems(page.items);
        setCursor(page.nextCursor);
        setError(null);
      })
      .catch((e: unknown) => alive && setError(errorMessage(e)));
    return () => {
      alive = false;
    };
  }, [state, version, attempt]);
  useEffect(() => {
    shown.current = Math.max(PAGE, Math.min(200, items?.length ?? 0));
  }, [items]);

  useEffect(
    () =>
      onDownloadChanged((event) =>
        setItems(
          (current) =>
            current &&
            current.map((item) =>
              item.chapter.id === event.chapterId
                ? { ...item, chapter: { ...item.chapter, download: { id: event.id, status: event.status, pagesDone: event.pagesDone, pagesTotal: event.pagesTotal, error: event.error }, state: event.comicId ? "offline" : item.chapter.state } }
                : item,
            ),
        ),
      ),
    [],
  );

  const more = async () => {
    if (cursor === null) return;
    setLoadingMore(true);
    try {
      const page = await api.chapterFeed({ state, before: cursor, limit: PAGE });
      setItems((current) => [...(current ?? []), ...page.items]);
      setCursor(page.nextCursor);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setLoadingMore(false);
    }
  };

  const setRead = useCallback(
    async (item: FeedItem, read: boolean) => {
      const id = item.chapter.id;
      setBusy((b) => new Set([...b, id]));
      try {
        const [info] = await api.chaptersSetRead([id], read);
        setItems((current) => {
          if (!current) return current;
          // Com o filtro de lidos ou não lidos, o que mudou de lado sai da lista.
          if ((state === "unread" && read) || (state === "read" && !read)) return current.filter((i) => i.chapter.id !== id);
          return current.map((i) => (i.chapter.id === id && info ? { ...i, chapter: { ...i.chapter, readState: info.readState, isNew: info.isNew, completedAt: info.completedAt } } : i));
        });
      } catch (e) {
        toast.error("Não foi possível alterar o estado de leitura", errorMessage(e));
      } finally {
        setBusy((b) => new Set([...b].filter((x) => x !== id)));
      }
    },
    [state, toast],
  );
  const download = async (item: FeedItem) => {
    try {
      await api.downloadsEnqueue([item.chapter.id]);
    } catch (e) {
      toast.error("Não foi possível iniciar o download", errorMessage(e));
    }
  };
  const cancel = async (downloadId: number) => {
    try {
      await api.downloadCancel(downloadId);
    } catch (e) {
      toast.error("Não foi possível cancelar", errorMessage(e));
    }
  };

  // J e K movem o foco entre as linhas, como nos leitores de feed.
  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const key = e.key.toLowerCase();
    if (key !== "j" && key !== "k") return;
    const rows = [...e.currentTarget.querySelectorAll<HTMLButtonElement>("[data-feed-row]")];
    if (rows.length === 0) return;
    e.preventDefault();
    const at = rows.indexOf(document.activeElement as HTMLButtonElement);
    const next = at < 0 ? 0 : Math.min(rows.length - 1, Math.max(0, at + (key === "j" ? 1 : -1)));
    rows[next]!.focus();
  };

  if (error && !items) {
    return (
      <div className="p-6">
        <ErrorState
          title="Não foi possível carregar os capítulos novos"
          message={error}
          action={
            <Button size="sm" onClick={() => setAttempt((n) => n + 1)}>
              Tentar novamente
            </Button>
          }
        />
      </div>
    );
  }
  if (!items) {
    return (
      <div className="flex justify-center py-16">
        <Spinner label="Carregando capítulos novos…" />
      </div>
    );
  }
  if (items.length === 0) {
    return (
      <EmptyState icon={Newspaper} title={FEED_EMPTY[state]}>
        Os capítulos que chegarem nas obras da sua biblioteca aparecem aqui, por dia.
      </EmptyState>
    );
  }
  return (
    <div className="mx-auto max-w-3xl px-6 py-4" onKeyDown={onKeyDown} data-testid="chapter-feed">
      {groupByDay(items, now).map((day) => (
        <section key={day.key} aria-labelledby={`feed-${day.key}`} className="mb-4">
          <h2 id={`feed-${day.key}`} className="px-3 pb-1 text-xs font-semibold tracking-wide text-muted uppercase first-letter:uppercase">
            {day.label}
          </h2>
          <ul className="rounded-md border border-border">
            {day.items.map((item) => (
              <FeedRow
                key={item.chapter.id}
                item={item}
                busy={busy.has(item.chapter.id)}
                onRead={() => nav.navigate({ name: "chapter", id: item.chapter.id })}
                onSetRead={(read) => void setRead(item, read)}
                onDownload={() => void download(item)}
                onCancel={(id) => void cancel(id)}
                onOpenSeries={() => nav.navigate({ name: "series", id: item.seriesId })}
              />
            ))}
          </ul>
        </section>
      ))}
      {error && <p role="alert" className="px-3 text-sm text-danger">{error}</p>}
      {cursor !== null && (
        <div className="flex justify-center py-3">
          <Button loading={loadingMore} onClick={() => void more()}>
            Carregar mais
          </Button>
        </div>
      )}
    </div>
  );
}
