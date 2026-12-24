import { Fragment, forwardRef, useCallback, useEffect, useImperativeHandle, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { SourceText } from "../../components/SourceText";
import type { PDFDocumentProxy } from "pdfjs-dist";
import { cn } from "../../components/cn";
import { DEFAULT_ASPECT, spreadHeight, verticalPageWidth, webtoonWidth, type Size } from "@prancha/shared/domain/reader";
import type { FitMode, ReadingDirection } from "@prancha/shared/domain/settings";
import type { PageSrc } from "@prancha/shared/services/urls";
import { PageView } from "./PageView";
import { useTouchGestures, type TouchGestures } from "./touch";

/** Toque no celular: o leitor decide o que fazer com um toque e um arrasto; a vista cuida do zoom. */
export interface ReaderTouch {
  onTap: (x: number) => void;
  onSwipe?: (direction: -1 | 1) => void;
  setZoom: (zoom: number) => void;
}

const TOUCH_MIN_ZOOM = 1;
const TOUCH_MAX_ZOOM = 4;
/** Duplo toque: amplia neste tanto no ponto tocado; de novo, volta ao ajuste. */
const DOUBLE_TAP_ZOOM = 2.5;

/**
 * Pinça e duplo toque com o ponto tocado parado na tela. Durante a pinça só a escala do conteúdo muda (rápido,
 * sem redesenhar as páginas); ao soltar, o zoom de verdade é aplicado e a rolagem compensa a mudança de tamanho.
 */
function useTouchZoom(
  viewport: React.RefObject<HTMLDivElement | null>,
  content: React.RefObject<HTMLDivElement | null>,
  zoom: number,
  touch: ReaderTouch | undefined,
  extra: Partial<TouchGestures>,
) {
  const anchor = useRef<{ x: number; y: number; f: number } | null>(null);
  useLayoutEffect(() => {
    const a = anchor.current;
    const el = viewport.current;
    if (!a || !el) return;
    anchor.current = null;
    keepPoint(el, a);
  }, [zoom, viewport]);
  const zoomTo = (next: number, x: number, y: number) => {
    const z = Math.min(TOUCH_MAX_ZOOM, Math.max(TOUCH_MIN_ZOOM, next));
    if (!touch || Math.abs(z - zoom) < 0.01) return;
    anchor.current = { x, y, f: z / zoom };
    touch.setZoom(z);
  };
  const clearScale = () => {
    if (content.current) scaleContent(content.current, null);
  };
  useTouchGestures(
    viewport,
    touch && {
      onTap: touch.onTap,
      onDoubleTap: (x, y) => zoomTo(zoom > 1.05 ? 1 : DOUBLE_TAP_ZOOM, x, y),
      onPinch: (scale, x, y) => {
        const el = viewport.current;
        const c = content.current;
        if (el && c) scaleContent(c, { scale, x: x + el.scrollLeft, y: y + el.scrollTop });
      },
      onPinchEnd: (scale, x, y) => {
        clearScale();
        zoomTo(zoom * scale, x, y);
      },
      ...extra,
    },
  );
}

/** Depois do zoom, o ponto que estava sob os dedos continua no mesmo lugar da tela. */
function keepPoint(el: HTMLElement, a: { x: number; y: number; f: number }) {
  el.scrollLeft = (el.scrollLeft + a.x) * a.f - a.x;
  el.scrollTop = (el.scrollTop + a.y) * a.f - a.y;
}

/** Escala provisória durante a pinça, a partir do centro dela; `null` desfaz. */
function scaleContent(c: HTMLElement, s: { scale: number; x: number; y: number } | null) {
  c.style.transformOrigin = s ? `${s.x}px ${s.y}px` : "";
  c.style.transform = s ? `scale(${s.scale})` : "";
}

export function useViewportSize(ref: React.RefObject<HTMLElement | null>): Size {
  const [size, setSize] = useState<Size>({ width: 0, height: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const update = () => setSize({ width: el.clientWidth, height: el.clientHeight });
    update();
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, [ref]);
  return size;
}

const aspectOf = (s: Size | undefined) => (s && s.height > 0 ? s.width / s.height : DEFAULT_ASPECT);

interface PagedProps {
  pageSrc: PageSrc;
  spread: number[];
  sizes: ReadonlyMap<number, Size>;
  fit: FitMode;
  zoom: number;
  direction: ReadingDirection;
  pdf: PDFDocumentProxy | null;
  onSize: (i: number, s: Size) => void;
  /** Roda do mouse: devolve true quando consumiu o evento para virar a página. */
  onWheelEdge: (delta: number, atStart: boolean, atEnd: boolean) => boolean;
  touch?: ReaderTouch;
}

/** Página única ou dupla. O conteúdo maior que a janela pode ser rolado. */
export function PagedView({ pageSrc, spread, sizes, fit, zoom, direction, pdf, onSize, onWheelEdge, touch }: PagedProps) {
  const viewport = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  // Sem zoom, as bordas viram a página na hora e arrastar para o lado também; com zoom, arrastar move a página.
  useTouchZoom(viewport, content, zoom, touch, {
    immediate: (x) => zoom <= 1.01 && (x < 0.3 || x > 0.7),
    onSwipe: touch?.onSwipe,
    canSwipe: () => zoom <= 1.01,
  });
  const size = useViewportSize(viewport);
  const aspects = spread.map((i) => aspectOf(sizes.get(i)));
  const padding = 16;
  const inner = { width: Math.max(1, size.width - padding * 2), height: Math.max(1, size.height - padding * 2) };
  const h = spreadHeight(aspects, fit, zoom, inner);
  const ordered = direction === "rtl" ? [...spread].reverse() : spread;
  const key = spread.join("-");

  // Ao virar a página, volta ao início (canto superior do lado de leitura).
  useLayoutEffect(() => {
    const el = viewport.current;
    if (!el) return;
    el.scrollTop = 0;
    el.scrollLeft = direction === "rtl" ? el.scrollWidth : 0;
  }, [key, direction]);

  const onWheelEdgeRef = useRef(onWheelEdge);
  useEffect(() => {
    onWheelEdgeRef.current = onWheelEdge;
  });
  useEffect(() => {
    const el = viewport.current;
    if (!el) return;
    const handler = (e: WheelEvent) => {
      if (e.ctrlKey) return; // zoom tratado no leitor
      const atStart = el.scrollTop <= 1;
      const atEnd = el.scrollTop + el.clientHeight >= el.scrollHeight - 1;
      if (onWheelEdgeRef.current(e.deltaY, atStart, atEnd)) e.preventDefault();
    };
    el.addEventListener("wheel", handler, { passive: false });
    return () => el.removeEventListener("wheel", handler);
  }, []);

  return (
    <div ref={viewport} className="h-full w-full overflow-auto outline-none" data-reader-viewport tabIndex={-1}>
      <div ref={content} className="flex min-h-full min-w-full" style={{ padding }}>
        <div className="m-auto flex items-center" key={key}>
          {size.width > 0 &&
            ordered.map((i) => (
              <PageView
                key={i}
                src={pageSrc}
                index={i}
                width={Math.floor(h * aspectOf(sizes.get(i)))}
                height={h}
                pdf={pdf}
                onSize={onSize}
              />
            ))}
        </div>
      </div>
    </div>
  );
}

interface VerticalProps {
  pageSrc: PageSrc;
  /** Coluna estreita e sem espaço entre as páginas, como as tiras foram desenhadas. */
  webtoon: boolean;
  /** Aparece depois da última página. */
  footer?: ReactNode;
  /** Página em que cada capítulo começa, com o título, para marcar a passagem de um para o outro. */
  chapterStarts: ReadonlyMap<number, string>;
  count: number;
  sizes: ReadonlyMap<number, Size>;
  fit: FitMode;
  zoom: number;
  pdf: PDFDocumentProxy | null;
  startPage: number;
  startRatio: number;
  onSize: (i: number, s: Size) => void;
  /** Página atual e posição relativa dentro dela (0–1). */
  onPosition: (page: number, ratio: number, scroll: ScrollInfo) => void;
  touch?: ReaderTouch;
}

export interface ScrollInfo {
  /** A rolagem veio da pessoa (roda, toque, teclado, barra), e não da restauração da posição. */
  user: boolean;
  /** A maior página cuja borda de baixo já entrou na tela, com tolerância de arredondamento. -1 se nenhuma. */
  passed: number;
}

/** Diferenças de altura e arredondamento: até aqui, a borda de baixo da página conta como alcançada. */
export const BOTTOM_TOLERANCE_PX = 4;

export interface VerticalHandle {
  scrollToPage: (page: number, ratio?: number) => void;
}

const GAP = 6;

/** Rolagem contínua. Só monta as páginas próximas da área visível. */
export const VerticalView = forwardRef<VerticalHandle, VerticalProps>(function VerticalView(
  { pageSrc, webtoon, footer, chapterStarts, count, sizes, fit, zoom, pdf, startPage, startRatio, onSize, onPosition, touch },
  ref,
) {
  const viewport = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  useTouchZoom(viewport, content, zoom, touch, {});
  const size = useViewportSize(viewport);
  const pageEls = useRef<Array<HTMLDivElement | null>>([]);
  const [range, setRange] = useState<[number, number]>([Math.max(0, startPage - 2), startPage + 3]);
  const restored = useRef(false);

  const layout = useCallback(
    (i: number) => {
      const aspect = aspectOf(sizes.get(i));
      const w = webtoon ? webtoonWidth(zoom, size.width) : verticalPageWidth(aspect, fit, zoom, { width: Math.max(1, size.width - 24), height: Math.max(1, size.height - 12) });
      return { w, h: Math.floor(w / aspect) };
    },
    [webtoon, sizes, fit, zoom, size.width, size.height],
  );

  const scrollToPage = useCallback((page: number, ratio = 0) => {
    const el = viewport.current;
    const target = pageEls.current[page];
    if (!el || !target) return;
    el.scrollTop = target.offsetTop + ratio * target.offsetHeight;
  }, []);

  useImperativeHandle(ref, () => ({ scrollToPage }), [scrollToPage]);

  // Restaura a posição salva assim que o layout tem tamanho.
  useLayoutEffect(() => {
    if (restored.current || size.width === 0) return;
    restored.current = true;
    scrollToPage(startPage, startRatio);
    // As setas e o espaço já rolam, sem precisar clicar na página antes.
    viewport.current?.focus({ preventScroll: true });
  }, [size.width, startPage, startRatio, scrollToPage]);

  const onPositionRef = useRef(onPosition);
  useEffect(() => {
    onPositionRef.current = onPosition;
  });

  // Só rolagem feita pela pessoa conta como leitura: a restauração da posição também rola a tela.
  const userScrolled = useRef(false);
  useEffect(() => {
    const el = viewport.current;
    if (!el) return;
    const mark = () => {
      userScrolled.current = true;
    };
    const events = ["wheel", "touchmove", "keydown", "pointerdown"] as const;
    for (const name of events) el.addEventListener(name, mark, { passive: true });
    return () => {
      for (const name of events) el.removeEventListener(name, mark);
    };
  }, []);

  useEffect(() => {
    const el = viewport.current;
    if (!el) return;
    let frame = 0;
    const measure = () => {
      frame = 0;
      const probe = el.scrollTop + el.clientHeight * 0.25;
      let current = 0;
      for (let i = 0; i < pageEls.current.length; i++) {
        const p = pageEls.current[i];
        if (!p) continue;
        if (p.offsetTop <= probe) current = i;
        else break;
      }
      // No fim da rolagem a última página pode ser curta demais para passar pela marca.
      if (el.scrollTop + el.clientHeight >= el.scrollHeight - 2) current = count - 1;
      const p = pageEls.current[current];
      const ratio = p && p.offsetHeight > 0 ? Math.min(1, Math.max(0, (el.scrollTop - p.offsetTop) / p.offsetHeight)) : 0;
      const visibleEnd = el.scrollTop + el.clientHeight;
      let last = current;
      while (last + 1 < pageEls.current.length && (pageEls.current[last + 1]?.offsetTop ?? Infinity) < visibleEnd) last++;
      setRange((r) => {
        const next: [number, number] = [Math.max(0, current - 2), Math.min(count - 1, last + 3)];
        return r[0] === next[0] && r[1] === next[1] ? r : next;
      });
      let passed = -1;
      for (let i = 0; i < pageEls.current.length; i++) {
        const p = pageEls.current[i];
        if (!p) continue;
        if (p.offsetTop + p.offsetHeight <= visibleEnd + BOTTOM_TOLERANCE_PX) passed = i;
        else break;
      }
      if (restored.current) onPositionRef.current(current, ratio, { user: userScrolled.current, passed });
    };
    const onScroll = () => {
      if (!frame) frame = requestAnimationFrame(measure);
    };
    el.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      el.removeEventListener("scroll", onScroll);
      if (frame) cancelAnimationFrame(frame);
    };
  }, [count]);

  // Zoom, ajuste, janela ou o tamanho real de uma página mudaram a altura das páginas sem rolar a tela (no topo,
  // por exemplo): as que passaram a aparecer precisam ser montadas, em vez de ficarem como espaço vazio.
  useEffect(() => {
    viewport.current?.dispatchEvent(new Event("scroll"));
  }, [layout]);

  return (
    <div ref={viewport} className="h-full w-full overflow-auto outline-none [overflow-anchor:auto]" data-reader-viewport tabIndex={-1}>
      <div ref={content} className={cn("flex flex-col items-center", !webtoon && "py-1.5")} style={{ gap: webtoon ? 0 : GAP }}>
        {size.width > 0 &&
          Array.from({ length: count }, (_, i) => {
            const { w, h } = layout(i);
            const mounted = i >= range[0] && i <= range[1];
            const chapterTitle = chapterStarts.get(i);
            return (
              <Fragment key={i}>
                {chapterTitle !== undefined && (
                  <div className="flex shrink-0 items-center gap-3 py-5 text-xs text-muted" style={{ width: w }} data-testid="chapter-start">
                    <span className="h-px flex-1 bg-border" aria-hidden />
                    <span className="max-w-[70%] truncate">A partir daqui: <SourceText>{chapterTitle}</SourceText></span>
                    <span className="h-px flex-1 bg-border" aria-hidden />
                  </div>
                )}
                <div
                  ref={(el) => {
                    pageEls.current[i] = el;
                  }}
                  data-page={i}
                  style={{ width: w, height: h }}
                  className="shrink-0"
                >
                  {mounted ? (
                    <PageView src={pageSrc} index={i} width={w} height={h} pdf={pdf} onSize={onSize} flush={webtoon} />
                  ) : (
                    <div className="h-full w-full rounded-sm bg-surface/40" aria-hidden />
                  )}
                </div>
              </Fragment>
            );
          })}
      </div>
      {size.width > 0 && footer && <div className="py-12">{footer}</div>}
    </div>
  );
});
