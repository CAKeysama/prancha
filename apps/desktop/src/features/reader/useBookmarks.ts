import { useCallback, useEffect, useState } from "react";
import { targetKey, type BookmarkTarget } from "@prancha/shared/domain/bookmarks";
import { api } from "@prancha/shared/services/api";

const NONE: ReadonlySet<number> = new Set();

/**
 * Páginas marcadas do trecho que está na tela (M15): a HQ inteira ou o capítulo atual da sequência.
 * Recebe o alvo em partes para não recarregar a cada render, já que o objeto do capítulo muda de identidade.
 */
export function useBookmarks(kind: BookmarkTarget["kind"] | undefined, id: number | undefined) {
  const key = kind && id !== undefined ? targetKey({ kind, id }) : null;
  const [state, setState] = useState<{ key: string | null; pages: ReadonlySet<number> }>({ key: null, pages: NONE });

  useEffect(() => {
    if (!kind || id === undefined) return;
    let alive = true;
    const loaded = targetKey({ kind, id });
    api
      .bookmarksList({ kind, id })
      .then((list) => alive && setState({ key: loaded, pages: new Set(list.map((b) => b.pageIndex)) }))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [kind, id]);

  /** Marca ou desmarca. Devolve se a página ficou marcada. */
  const toggle = useCallback(
    async (pageIndex: number): Promise<boolean> => {
      if (!kind || id === undefined) return false;
      const marked = await api.bookmarkToggle({ kind, id }, pageIndex);
      const changed = targetKey({ kind, id });
      setState((s) => {
        const pages = new Set(s.key === changed ? s.pages : NONE);
        if (marked) pages.add(pageIndex);
        else pages.delete(pageIndex);
        return { key: changed, pages };
      });
      return marked;
    },
    [kind, id],
  );

  return { pages: state.key === key ? state.pages : NONE, toggle, enabled: key !== null };
}
