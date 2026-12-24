// Marcadores de página (M15). Um marcador aponta para uma HQ da biblioteca ou para um capítulo online; a HQ baixada
// de um capítulo usa o marcador do capítulo (o backend resolve).

/** Onde a página marcada está. */
export type BookmarkTarget = { kind: "comic"; id: number } | { kind: "chapter"; id: number };

export interface Bookmark {
  id: number;
  pageIndex: number;
  createdAt: number;
}

export interface SeriesBookmark extends Bookmark {
  chapterId: number;
  chapterTitle: string;
  chapterNumber: string | null;
}

/** Chave estável de um alvo, para guardar a lista de cada capítulo da sequência. */
export const targetKey = (target: BookmarkTarget) => `${target.kind}:${target.id}`;

/** O que o leitor diz ao marcar ou desmarcar. */
export const bookmarkToast = (marked: boolean, pageIndex: number) => (marked ? `Página ${pageIndex + 1} marcada.` : `Marcador da página ${pageIndex + 1} removido.`);

/** Página de um marcador numa lista: "Página 12". */
export const bookmarkPageLabel = (pageIndex: number) => `Página ${pageIndex + 1}`;

/** Onde a leitura abre a partir de um marcador. Uma página que já não existe (arquivo trocado) vira a última. */
export function clampBookmarkPage(pageIndex: number, pageCount: number): number {
  if (pageCount <= 0) return 0;
  return Math.min(Math.max(0, pageIndex), pageCount - 1);
}

/** Marcadores de uma obra agrupados por capítulo, na ordem em que chegaram (a dos capítulos). */
export function groupByChapter(list: SeriesBookmark[]): Array<{ chapterId: number; chapterTitle: string; items: SeriesBookmark[] }> {
  const groups: Array<{ chapterId: number; chapterTitle: string; items: SeriesBookmark[] }> = [];
  for (const item of list) {
    const last = groups.at(-1);
    if (last && last.chapterId === item.chapterId) last.items.push(item);
    else groups.push({ chapterId: item.chapterId, chapterTitle: item.chapterTitle, items: [item] });
  }
  return groups;
}
