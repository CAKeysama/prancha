// Marcadores de página (M15): regras puras.
import { describe, expect, it } from "vitest";
import { bookmarkPageLabel, bookmarkToast, clampBookmarkPage, groupByChapter, targetKey, type SeriesBookmark } from "../../src/domain/bookmarks";
import { DEFAULT_SHORTCUTS, actionForKey, sanitizeShortcuts } from "../../src/domain/shortcuts";

const mark = (id: number, chapterId: number, pageIndex: number): SeriesBookmark => ({ id, chapterId, chapterTitle: `Cap ${chapterId}`, chapterNumber: String(chapterId), pageIndex, createdAt: id });

describe("Marcadores", () => {
  it("as páginas aparecem contadas a partir de 1", () => {
    expect(bookmarkPageLabel(0)).toBe("Página 1");
    expect(bookmarkToast(true, 11)).toBe("Página 12 marcada.");
    expect(bookmarkToast(false, 11)).toBe("Marcador da página 12 removido.");
  });

  it("uma página que já não existe abre na última", () => {
    expect(clampBookmarkPage(4, 10)).toBe(4);
    expect(clampBookmarkPage(14, 10)).toBe(9);
    expect(clampBookmarkPage(-1, 10)).toBe(0);
    expect(clampBookmarkPage(3, 0)).toBe(0);
  });

  it("agrupa por capítulo mantendo a ordem dos capítulos", () => {
    const groups = groupByChapter([mark(1, 5, 0), mark(2, 5, 3), mark(3, 2, 1)]);
    expect(groups.map((g) => [g.chapterId, g.items.map((i) => i.pageIndex)])).toEqual([
      [5, [0, 3]],
      [2, [1]],
    ]);
  });

  it("a chave separa HQ de capítulo com o mesmo id", () => {
    expect(targetKey({ kind: "comic", id: 3 })).not.toBe(targetKey({ kind: "chapter", id: 3 }));
  });

  it("B é o atalho padrão, e atalhos salvos antes do recurso ganham o novo", () => {
    expect(actionForKey(DEFAULT_SHORTCUTS, "B")).toBe("bookmark");
    const old = { ...DEFAULT_SHORTCUTS } as Record<string, string[]>;
    delete old.bookmark;
    expect(sanitizeShortcuts(old).bookmark).toEqual(["B"]);
  });
});
