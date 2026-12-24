import { useEffect, useState } from "react";
import { SourceText } from "../../components/SourceText";
import { BookmarkCheck, X } from "lucide-react";
import { IconButton } from "../../components/Button";
import { useToast } from "../../components/Toast";
import { bookmarkPageLabel, groupByChapter, type Bookmark, type SeriesBookmark } from "@prancha/shared/domain/bookmarks";
import { formatDate } from "@prancha/shared/domain/progress";
import { api, errorMessage } from "@prancha/shared/services/api";
import { useNav } from "../../app/navigation";

/** Uma página marcada: abre a leitura nela, e o X apaga o marcador. */
function BookmarkItem({ item, onOpen, onRemove, disabled }: { item: Bookmark; onOpen: () => void; onRemove: () => void; disabled?: boolean }) {
  const label = bookmarkPageLabel(item.pageIndex);
  return (
    <li className="flex items-center gap-0.5 rounded-full border border-border pr-0.5">
      <button
        type="button"
        onClick={onOpen}
        disabled={disabled}
        title={`Marcada em ${formatDate(item.createdAt)}`}
        className="inline-flex h-7 items-center gap-1.5 rounded-full pr-1 pl-2.5 text-sm hover:bg-hover focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent disabled:opacity-60"
      >
        <BookmarkCheck aria-hidden size={14} className="text-accent" />
        {label}
      </button>
      <IconButton icon={X} label={`Remover o marcador da ${label.toLowerCase()}`} onClick={onRemove} size="sm" />
    </li>
  );
}

function useRemove<T extends Bookmark>(setList: (update: (list: T[] | null) => T[] | null) => void) {
  const toast = useToast();
  return (item: T) =>
    api
      .bookmarkRemove(item.id)
      .then(() => setList((list) => list && list.filter((b) => b.id !== item.id)))
      .catch((e: unknown) => toast.error("Não foi possível remover o marcador", errorMessage(e)));
}

/** Marcadores de uma HQ da biblioteca, nos detalhes. Some quando não há nenhum. */
export function ComicBookmarks({ comicId, missing }: { comicId: number; missing: boolean }) {
  const nav = useNav();
  const [list, setList] = useState<Bookmark[] | null>(null);
  useEffect(() => {
    let alive = true;
    api
      .bookmarksList({ kind: "comic", id: comicId })
      .then((items) => alive && setList(items))
      .catch(() => alive && setList([]));
    return () => {
      alive = false;
    };
  }, [comicId]);
  const remove = useRemove(setList);
  if (!list || list.length === 0) return null;
  return (
    <section aria-labelledby="comic-bookmarks" data-testid="comic-bookmarks">
      <h2 id="comic-bookmarks" className="mt-6 mb-2 text-base font-semibold">
        Marcadores
      </h2>
      <ul className="flex flex-wrap gap-1.5">
        {list.map((item) => (
          <BookmarkItem key={item.id} item={item} disabled={missing} onOpen={() => nav.navigate({ name: "reader", id: comicId, page: item.pageIndex })} onRemove={() => void remove(item)} />
        ))}
      </ul>
    </section>
  );
}

/** Marcadores de todos os capítulos de uma obra, agrupados por capítulo. Some quando não há nenhum. */
export function SeriesBookmarks({ seriesId, version }: { seriesId: number; version?: number }) {
  const nav = useNav();
  const [list, setList] = useState<SeriesBookmark[] | null>(null);
  useEffect(() => {
    let alive = true;
    api
      .seriesBookmarks(seriesId)
      .then((items) => alive && setList(items))
      .catch(() => alive && setList([]));
    return () => {
      alive = false;
    };
  }, [seriesId, version]);
  const remove = useRemove(setList);
  if (!list || list.length === 0) return null;
  return (
    <section aria-labelledby="series-bookmarks" data-testid="series-bookmarks" className="mt-6">
      <h2 id="series-bookmarks" className="mb-2 text-base font-semibold">
        Marcadores
      </h2>
      <div className="flex flex-col gap-2">
        {groupByChapter(list).map((group) => (
          <div key={group.chapterId} className="flex flex-wrap items-center gap-1.5">
            <h3 className="mr-1 text-sm text-muted"><SourceText>{group.chapterTitle}</SourceText></h3>
            <ul className="flex flex-wrap gap-1.5" aria-label={`Marcadores de ${group.chapterTitle}`}>
              {group.items.map((item) => (
                <BookmarkItem
                  key={item.id}
                  item={item}
                  onOpen={() => nav.navigate({ name: "chapter", id: item.chapterId, page: item.pageIndex })}
                  onRemove={() => void remove(item)}
                />
              ))}
            </ul>
          </div>
        ))}
      </div>
    </section>
  );
}
