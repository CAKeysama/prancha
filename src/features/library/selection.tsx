// Seleção múltipla nas listas da biblioteca (M26). Fora de uma lista com seleção (tela inicial), os cartões
// funcionam como sempre: o contexto fica vazio e nenhum clique muda de sentido.

import { createContext, useContext } from "react";
import { Check } from "lucide-react";
import { cn } from "../../components/cn";

interface Modifiers {
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
}

export interface SelectionApi {
  /** Há algo selecionado: as caixas de seleção ficam à vista. */
  active: boolean;
  isSelected: (key: string) => boolean;
  /** Clique no item com Ctrl ou Shift. Devolve `true` quando o clique virou seleção (e não abre o item). */
  pointer: (key: string, modifiers: Modifiers) => boolean;
  /** A caixa de seleção do item. Com Shift, junta o intervalo desde o último marcado. */
  toggle: (key: string, shift: boolean) => void;
}

export const SelectionContext = createContext<SelectionApi | null>(null);

export interface ItemSelect {
  selected: boolean;
  active: boolean;
  pointer: (modifiers: Modifiers) => boolean;
  toggle: (shift: boolean) => void;
}

export function useItemSelection(key: string): ItemSelect | null {
  const ctx = useContext(SelectionContext);
  if (!ctx) return null;
  return { selected: ctx.isSelected(key), active: ctx.active, pointer: (m) => ctx.pointer(key, m), toggle: (shift) => ctx.toggle(key, shift) };
}

/** A caixa de seleção de um item: aparece ao passar o mouse ou focar e fica à vista enquanto há seleção. */
export function SelectBox({ select, title, className }: { select: ItemSelect; title: string; className?: string }) {
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={select.selected}
      aria-label={`Selecionar ${title}`}
      data-testid="select-item"
      onClick={(e) => select.toggle(e.shiftKey)}
      className={cn(
        "inline-flex size-6 shrink-0 items-center justify-center rounded-md border transition-opacity focus-visible:opacity-100",
        select.selected ? "border-accent-emphasis bg-accent-emphasis text-on-emphasis" : "border-border-control bg-bg/90 text-transparent hover:text-muted",
        select.active || select.selected ? "opacity-100" : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100",
        className,
      )}
    >
      <Check size={14} strokeWidth={3} aria-hidden />
    </button>
  );
}
