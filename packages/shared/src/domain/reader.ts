// Regras puras do leitor (testadas em packages/shared/tests/reader.test.ts).

import type { FitMode, ReaderMode, ReadingDirection } from "./settings";
import type { BookmarkTarget } from "./bookmarks";

export interface Size {
  width: number;
  height: number;
}

/** Proporção padrão (largura/altura) enquanto o tamanho real da página não é conhecido. */
export const DEFAULT_ASPECT = 2 / 3;

const ZOOM_STEPS = [0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3, 4];
const MIN_ZOOM = ZOOM_STEPS[0]!;
const MAX_ZOOM = ZOOM_STEPS[ZOOM_STEPS.length - 1]!;

export function zoomIn(z: number): number {
  return ZOOM_STEPS.find((s) => s > z + 1e-6) ?? MAX_ZOOM;
}

export function zoomOut(z: number): number {
  return [...ZOOM_STEPS].reverse().find((s) => s < z - 1e-6) ?? MIN_ZOOM;
}

function isWide(size: Size | undefined): boolean {
  return !!size && size.width > size.height * 1.05;
}

/**
 * Agrupa as páginas em "visões". Página dupla: pares lado a lado; a capa pode ficar sozinha
 * e páginas largas (duplas já digitalizadas juntas) nunca são pareadas.
 */
export function buildSpreads(count: number, mode: ReaderMode, coverAlone: boolean, sizes: ReadonlyMap<number, Size>, chapterStarts: ReadonlySet<number> = new Set()): number[][] {
  if (count <= 0) return [];
  if (mode !== "double") return Array.from({ length: count }, (_, i) => [i]);
  const spreads: number[][] = [];
  let i = 0;
  while (i < count) {
    const a = i;
    const b = i + 1;
    const cover = coverAlone && (a === 0 || chapterStarts.has(a));
    if (!cover && b < count && !chapterStarts.has(b) && !isWide(sizes.get(a)) && !isWide(sizes.get(b))) {
      spreads.push([a, b]);
      i += 2;
    } else {
      spreads.push([a]);
      i += 1;
    }
  }
  return spreads;
}

export function spreadIndexOf(spreads: number[][], page: number): number {
  const idx = spreads.findIndex((s) => s.includes(page));
  return idx === -1 ? 0 : idx;
}

/**
 * Altura (em px CSS) com que as páginas de uma visão são exibidas, para o ajuste e zoom escolhidos.
 * Todas as páginas de uma visão compartilham a mesma altura.
 */
export function spreadHeight(aspects: number[], fit: FitMode, zoom: number, viewport: Size): number {
  const sum = aspects.reduce((a, b) => a + b, 0) || DEFAULT_ASPECT;
  const byWidth = viewport.width / sum;
  const base = fit === "width" ? byWidth : fit === "height" ? viewport.height : Math.min(viewport.height, byWidth);
  return Math.max(1, Math.floor(base * zoom));
}

/** Largura de uma página no modo de rolagem vertical. */
export function verticalPageWidth(aspect: number, fit: FitMode, zoom: number, viewport: Size): number {
  const base = fit === "width" ? viewport.width : Math.min(viewport.width, viewport.height * aspect);
  return Math.max(1, Math.floor(base * zoom));
}

/** Um capítulo dentro da leitura: as páginas de todos formam uma sequência só. */
export interface ReaderChapter {
  /** Sem título, é uma HQ inteira, sem capítulos para distinguir. */
  title: string | null;
  first: number;
  count: number;
  /** A Leitura Guiada precisa do arquivo na biblioteca. */
  guidedComicId: number | null;
  /** Capítulos que faltam entre o anterior e este, como "Faltam 2 capítulos (13–14)". */
  gap?: string | null;
  /** Onde ficam os marcadores deste trecho (M15). Sem isto, a tecla de marcar não faz nada. */
  bookmark?: BookmarkTarget | null;
}

/** O que aparece no começo de um capítulo, depois do anterior. */
export const chapterStartLabel = (chapter: ReaderChapter) => `${chapter.title ?? ""}${chapter.gap ? ` · ${chapter.gap}` : ""}`;

export function chapterAt<T extends ReaderChapter>(chapters: T[], page: number): T {
  return chapters.findLast((chapter) => chapter.first <= page) ?? chapters[0]!;
}

/** O capítulo que a leitura terminou ao passar de `from` para `to`. Pular por cima de um capítulo não conta como ter lido. */
export function chapterLeftBehind<T extends ReaderChapter>(chapters: T[], from: number, to: number): T | null {
  const before = chapterAt(chapters, from);
  if (chapterAt(chapters, to) !== chapters[chapters.indexOf(before) + 1]) return null;
  const last = before.first + before.count - 1;
  return from >= last - Math.max(1, Math.floor(before.count / 10)) ? before : null;
}

/** Modos em que as páginas ficam numa rolagem só, em vez de virar uma a uma. */
export function isContinuous(mode: ReaderMode): boolean {
  return mode === "vertical" || mode === "webtoon";
}

/** A largura em que os webtoons costumam ser publicados. Numa tela grande, esticar mais só cansa a leitura. */
const WEBTOON_WIDTH = 800;

/** Largura da coluna do modo webtoon: não acompanha a janela, só o zoom. */
export function webtoonWidth(zoom: number, viewportWidth: number): number {
  return Math.max(1, Math.floor(Math.min(viewportWidth, WEBTOON_WIDTH * zoom)));
}

/** Pelo menos metade das páginas conhecidas bem mais altas que largas. Uma página alta solta num mangá não conta. */
export function hasTallPages(sizes: ReadonlyMap<number, Size>): boolean {
  const known = [...sizes.values()].filter((s) => s.width > 0);
  const tall = known.filter((s) => s.height >= s.width * 2);
  return tall.length > 0 && tall.length * 2 >= known.length;
}

/** Pistas antes de ver a primeira página. Capítulos em tiras costumam vir cortados em muitos pedaços. */
export function webtoonHint(genres: string[], pageCount: number): boolean {
  return pageCount >= 40 || genres.some((genre) => /webtoon|manhwa|manhua|long ?strip/i.test(genre));
}

export function clampPage(page: number, count: number): number {
  if (count <= 0) return 0;
  return Math.min(Math.max(0, Math.round(page)), count - 1);
}

export function nextMode(mode: ReaderMode): ReaderMode {
  return mode === "single" ? "double" : mode === "double" ? "vertical" : mode === "vertical" ? "webtoon" : "single";
}

export const MODE_LABELS: Record<ReaderMode, string> = {
  single: "Página única",
  double: "Página dupla",
  vertical: "Rolagem vertical",
  webtoon: "Webtoon",
};

/** "da direita para a esquerda, página dupla": o que foi escolhido para uma obra. Sem escolha, `null`. */
export function readerChoiceLabel(mode: ReaderMode | null, direction: ReadingDirection | null): string | null {
  const parts = [direction && (direction === "rtl" ? "da direita para a esquerda" : "da esquerda para a direita"), mode && MODE_LABELS[mode].toLowerCase()].filter(Boolean);
  if (parts.length === 0) return null;
  const text = parts.join(", ");
  return text[0]!.toUpperCase() + text.slice(1);
}

export const FIT_LABELS: Record<FitMode, string> = {
  page: "Ajustar à página",
  width: "Ajustar à largura",
  height: "Ajustar à altura",
};

/** Texto do indicador: "Página 3 de 20" ou "Páginas 2–3 de 20". */
export function pageIndicator(spread: number[], count: number): string {
  if (spread.length === 0 || count === 0) return "Sem páginas";
  const pages = [...spread].sort((a, b) => a - b).map((p) => p + 1);
  return pages.length === 2 ? `Páginas ${pages[0]}–${pages[1]} de ${count}` : `Página ${pages[0]} de ${count}`;
}

/** O que um clique na página faz quando o clique nas laterais está ligado. */
export type ZoneAction = "next" | "prev" | "scrollUp" | "scrollDown" | "toggleControls";

/** Largura de cada lateral, em fração da área de leitura. O centro fica com o resto (40%). */
export const SIDE_ZONE = 0.3;

/** Até aqui o ponteiro pode andar entre descer e subir e ainda ser clique. Mais que isso é arrasto. */
export const DRAG_THRESHOLD_PX = 6;

/** Zoom do duplo clique, a partir do ajuste. Outro duplo clique volta ao ajuste. */
export const DOUBLE_CLICK_ZOOM = 2;

/**
 * Ação do clique na posição `x` de uma área de largura `width`. Nas páginas, a lateral do lado da leitura avança
 * (direita em `ltr`, esquerda em `rtl`); na rolagem contínua, as laterais rolam uma tela, para cima ou para baixo.
 */
export function clickZoneAction(x: number, width: number, direction: ReadingDirection, continuous: boolean): ZoneAction {
  const at = width > 0 ? x / width : 0.5;
  if (at >= SIDE_ZONE && at <= 1 - SIDE_ZONE) return "toggleControls";
  const left = at < SIDE_ZONE;
  if (continuous) return left ? "scrollUp" : "scrollDown";
  return left === (direction === "rtl") ? "next" : "prev";
}

/** O ponteiro andou o bastante para ser arrasto, e não clique. */
export function isDrag(dx: number, dy: number): boolean {
  return Math.hypot(dx, dy) > DRAG_THRESHOLD_PX;
}

/** Ajustes de imagem das páginas (M11). */
export interface PageLook {
  dim: number;
  grayscale: boolean;
  invert: boolean;
}

/** O `filter` CSS das páginas, ou `none`. Só muda a exibição: o arquivo e as capas ficam como estão. */
export function pageFilter({ dim, grayscale, invert }: PageLook): string {
  const parts: string[] = [];
  if (grayscale) parts.push("grayscale(1)");
  if (invert) parts.push("invert(1)");
  const level = Math.min(80, Math.max(0, Math.round(dim)));
  if (level > 0) parts.push(`brightness(${(100 - level) / 100})`);
  return parts.length ? parts.join(" ") : "none";
}

export const BACKGROUND_LABELS = { theme: "Do tema", black: "Preto", white: "Branco" } as const;
