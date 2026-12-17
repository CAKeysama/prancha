import { useEffect, useRef, type PointerEvent } from "react";
import { clickZoneAction, isDrag, type ZoneAction } from "@prancha/shared/domain/reader";
import type { ReadingDirection } from "@prancha/shared/domain/settings";

/** Espera pelo segundo clique no centro antes de mostrar ou esconder os controles. */
export const DOUBLE_CLICK_MS = 250;

interface Options {
  /** Desligado na Leitura Guiada e com um painel aberto: nada de arrasto nem de zonas. */
  enabled: boolean;
  /** Clique nas laterais ligado nas configurações. Desligado, o clique passa direto e só o arrasto com zoom vale. */
  zones: boolean;
  direction: ReadingDirection;
  continuous: boolean;
  onAction: (action: ZoneAction, viewport: HTMLElement) => void;
  /** Duplo clique no centro, com o ponto dentro da área visível. Sem isto, o centro responde na hora. */
  onDoubleClick?: (point: { x: number; y: number }, viewport: HTMLElement) => void;
}

interface Press {
  id: number;
  x: number;
  y: number;
  left: number;
  top: number;
  el: HTMLElement;
  pan: boolean;
  dragging: boolean;
}

/** Botões, links e campos dentro da página (o fim do capítulo, por exemplo) mantêm o clique deles. */
const OWN_CLICK = "button, a, input, select, textarea, label, [role='dialog']";

function viewportOf(target: EventTarget | null): HTMLElement | null {
  const el = target as Element | null;
  if (!el?.closest || el.closest(OWN_CLICK)) return null;
  return el.closest<HTMLElement>("[data-reader-viewport]");
}

/**
 * A página passa da janela e dá para arrastá-la. Na rolagem contínua a altura sempre passa, e ali o arrasto
 * só vale com zoom na largura: a roda e a barra já rolam para baixo.
 */
function pannable(el: HTMLElement, continuous: boolean): boolean {
  const wide = el.scrollWidth > el.clientWidth + 1;
  const tall = el.scrollHeight > el.clientHeight + 1;
  return wide || (!continuous && tall);
}

/**
 * Ponteiro sobre a página: arrastar com o botão esquerdo move a página que passa da janela, e, com o clique nas
 * laterais ligado, o clique vira a página, rola ou mostra os controles. Andar mais de 6 px é arrasto, não clique.
 * O toque continua com a rolagem nativa; só o toque curto conta como clique.
 */
export function usePagePointer(options: Options) {
  const opts = useRef(options);
  useEffect(() => {
    opts.current = options;
  });
  const press = useRef<Press | null>(null);
  const pending = useRef<{ timer: number; x: number; y: number } | null>(null);

  const clearPending = () => {
    if (pending.current) window.clearTimeout(pending.current.timer);
    pending.current = null;
  };
  useEffect(() => clearPending, []);

  const onPointerDown = (e: PointerEvent<HTMLElement>) => {
    const o = opts.current;
    if (!o.enabled || e.button !== 0 || !e.isPrimary) return;
    const el = viewportOf(e.target);
    if (!el) return;
    press.current = {
      id: e.pointerId,
      x: e.clientX,
      y: e.clientY,
      left: el.scrollLeft,
      top: el.scrollTop,
      el,
      pan: e.pointerType !== "touch" && pannable(el, o.continuous),
      dragging: false,
    };
  };

  const onPointerMove = (e: PointerEvent<HTMLElement>) => {
    const p = press.current;
    if (!p) {
      // Só o cursor: a mão aberta avisa que a página pode ser arrastada.
      if (e.pointerType !== "mouse" || !opts.current.enabled) return;
      const el = viewportOf(e.target);
      if (el) el.style.cursor = pannable(el, opts.current.continuous) ? "grab" : "";
      return;
    }
    if (p.id !== e.pointerId) return;
    const dx = e.clientX - p.x;
    const dy = e.clientY - p.y;
    if (!p.dragging && isDrag(dx, dy)) {
      p.dragging = true;
      if (p.pan) {
        p.el.setPointerCapture?.(e.pointerId);
        p.el.style.cursor = "grabbing";
      }
    }
    if (p.dragging && p.pan) {
      p.el.scrollLeft = p.left - dx;
      p.el.scrollTop = p.top - dy;
    }
  };

  const end = (e: PointerEvent<HTMLElement>) => {
    const p = press.current;
    if (!p || p.id !== e.pointerId) return null;
    press.current = null;
    if (p.pan && p.el.hasPointerCapture?.(e.pointerId)) p.el.releasePointerCapture(e.pointerId);
    if (p.dragging && p.pan) p.el.style.cursor = "grab";
    return p;
  };

  const onPointerUp = (e: PointerEvent<HTMLElement>) => {
    const p = end(e);
    const o = opts.current;
    if (!p || p.dragging || !o.zones || !o.enabled) return;
    const rect = p.el.getBoundingClientRect();
    const point = { x: e.clientX - rect.left, y: e.clientY - rect.top };
    const action = clickZoneAction(point.x, rect.width, o.direction, o.continuous);
    if (action !== "toggleControls" || !o.onDoubleClick) {
      clearPending();
      o.onAction(action, p.el);
      return;
    }
    const first = pending.current;
    if (first && !isDrag(e.clientX - first.x, e.clientY - first.y)) {
      clearPending();
      o.onDoubleClick(point, p.el);
      return;
    }
    clearPending();
    const el = p.el;
    pending.current = {
      x: e.clientX,
      y: e.clientY,
      timer: window.setTimeout(() => {
        pending.current = null;
        if (opts.current.enabled && opts.current.zones) opts.current.onAction("toggleControls", el);
      }, DOUBLE_CLICK_MS),
    };
  };

  const onPointerCancel = (e: PointerEvent<HTMLElement>) => {
    end(e);
  };

  return { onPointerDown, onPointerMove, onPointerUp, onPointerCancel };
}
