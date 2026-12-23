import { forwardRef, useEffect, useRef, type ButtonHTMLAttributes, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Check, ChevronDown, MoreVertical, Search, X } from "lucide-react";
import type { LucideIcon } from "lucide-react";
import { IconButton } from "./Button";
import { Menu, type MenuEntry } from "./Menu";
import { cn } from "./cn";

// Peças do layout compacto (celular), no padrão do Material 3 e do design aprovado da Fase 2: a barra de topo só
// com ícones, uma linha de chips que rola de lado no lugar de selects e botões empilhados, e escolhas de lista
// numa folha que sobe de baixo. No desktop as telas continuam com os controles de sempre.

interface ChipProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children"> {
  /** Filtro ligado: fundo de destaque e a marca de seleção. */
  selected?: boolean;
  icon?: LucideIcon;
  /** Abre uma lista de opções (seta para baixo no fim). */
  dropdown?: boolean;
  children: ReactNode;
}

/** Chip de filtro: 32 px de altura e cantos de 8 px, como os do Material 3. */
export const Chip = forwardRef<HTMLButtonElement, ChipProps>(function Chip({ selected, icon: Icon, dropdown, className, children, type, ...rest }, ref) {
  return (
    <button
      ref={ref}
      type={type ?? "button"}
      aria-pressed={dropdown ? undefined : selected}
      className={cn(
        "inline-flex h-8 shrink-0 items-center gap-1.5 rounded-lg border px-3 text-sm font-medium whitespace-nowrap transition-colors active:bg-active",
        selected ? "border-transparent bg-accent-subtle text-fg" : "border-border-control/60 text-fg",
        className,
      )}
      {...rest}
    >
      {Icon ? <Icon size={16} aria-hidden className="-ml-0.5" /> : selected && !dropdown ? <Check size={16} aria-hidden className="-ml-1 text-accent-fg" /> : null}
      {children}
      {dropdown && <ChevronDown size={16} aria-hidden className="-mr-1 opacity-70" />}
    </button>
  );
});

/** Uma linha só de chips, que rola de lado e encosta nas bordas da tela. */
export function ChipRow({ label, children, className }: { label: string; children: ReactNode; className?: string }) {
  return (
    <div role="group" aria-label={label} className={cn("-mx-4 flex items-center gap-2 overflow-x-auto px-4 py-1 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden", className)}>
      {children}
    </div>
  );
}

/** Separa grupos de chips na mesma linha (o que mostrar | por onde filtrar). */
export function ChipDivider() {
  return <span aria-hidden className="mx-0.5 h-6 w-px shrink-0 bg-border" />;
}

/**
 * Chip no lugar de um `<select>`: mostra a opção escolhida e abre a lista numa folha. Fica destacado quando sai da
 * primeira opção (a padrão), para dar para ver de relance quais filtros estão ligados.
 */
export function SelectChip<T extends string>({ label, value, options, onChange }: { label: string; value: T; options: Array<{ value: T; label: string }>; onChange: (v: T) => void }) {
  const current = options.find((o) => o.value === value) ?? options[0];
  return (
    <Menu
      label={label}
      align="start"
      items={options.map((o) => ({ label: o.label, checked: o.value === value, onSelect: () => onChange(o.value) }))}
      trigger={(p) => (
        <Chip {...p} dropdown selected={value !== options[0]?.value} aria-label={`${label}: ${current?.label ?? ""}`}>
          {current?.label}
        </Chip>
      )}
    />
  );
}

interface ActionTileProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children"> {
  icon: LucideIcon;
  /** Estado ligado (favorito, acompanhando): fundo de destaque. */
  active?: boolean;
  /** Classe do ícone (cor, preenchimento, animação). */
  iconClassName?: string;
  iconFilled?: boolean;
  onIconAnimationEnd?: () => void;
  children: ReactNode;
}

/**
 * Botão em bloco, com o ícone em cima e o texto embaixo, para a fileira de ações da obra no celular (design
 * aprovado da Fase 2). Cada bloco cresce a partir do próprio texto, então "Acompanhando" cabe inteiro ao lado dos outros dois em 360 px.
 */
export const ActionTile = forwardRef<HTMLButtonElement, ActionTileProps>(function ActionTile(
  { icon: Icon, active, iconClassName, iconFilled, onIconAnimationEnd, className, children, type, ...rest },
  ref,
) {
  return (
    <button
      ref={ref}
      type={type ?? "button"}
      className={cn(
        "flex min-h-16 min-w-0 flex-auto flex-col items-center justify-center gap-1 rounded-xl border px-2 py-2 text-sm font-medium",
        "transition-[background-color,color,transform] duration-100 active:scale-[0.98] active:bg-active disabled:cursor-not-allowed disabled:opacity-60",
        active ? "border-transparent bg-accent-subtle text-accent-fg" : "border-border bg-surface text-fg",
        className,
      )}
      {...rest}
    >
      <Icon size={22} aria-hidden className={iconClassName} fill={iconFilled ? "currentColor" : "none"} onAnimationEnd={onIconAnimationEnd} />
      <span className="max-w-full truncate">{children}</span>
    </button>
  );
});

/** O "⋮" da barra de topo: as ações que não cabem como ícone vão para uma folha. */
export function OverflowMenu({ label = "Mais opções", items }: { label?: string; items: MenuEntry[] }) {
  return <Menu label={label} items={items} trigger={(p) => <IconButton {...p} icon={MoreVertical} label={label} />} />;
}

/** Barra de pesquisa do celular: pílula larga, sem borda, com a lupa dentro. */
export function SearchBar({
  label,
  placeholder,
  value,
  onChange,
  onSubmit,
  onFocus,
  onBlur,
  inputRef,
}: {
  label: string;
  placeholder?: string;
  value: string;
  onChange: (v: string) => void;
  /** Com `onSubmit`, a pesquisa só roda no Enter (Explorar consulta as fontes); sem ele, filtra enquanto digita. */
  onSubmit?: (v: string) => void;
  onFocus?: () => void;
  onBlur?: () => void;
  inputRef?: React.Ref<HTMLInputElement>;
}) {
  return (
    <form
      role="search"
      className="relative"
      onSubmit={(e) => {
        e.preventDefault();
        onSubmit?.(value);
        // Depois de pesquisar, o teclado do celular sai da frente dos resultados.
        e.currentTarget.querySelector("input")?.blur();
      }}
    >
      <Search size={20} aria-hidden className="pointer-events-none absolute top-1/2 left-4 -translate-y-1/2 text-muted" />
      <input
        ref={inputRef}
        type="search"
        enterKeyHint="search"
        aria-label={label}
        placeholder={placeholder ?? label}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape" && value) {
            e.stopPropagation();
            if (onSubmit) onSubmit("");
            else onChange("");
          }
        }}
        onFocus={onFocus}
        onBlur={onBlur}
        autoComplete="off"
        spellCheck={false}
        className="h-12 w-full rounded-full border border-transparent bg-surface pr-12 pl-12 text-lg placeholder:text-muted focus-visible:border-accent focus-visible:outline-none [&::-webkit-search-cancel-button]:hidden"
      />
      {value && (
        <button
          type="button"
          aria-label="Limpar pesquisa"
          onClick={() => (onSubmit ? onSubmit("") : onChange(""))}
          className="absolute top-1/2 right-1 grid size-10 -translate-y-1/2 place-items-center rounded-full text-muted active:bg-active"
        >
          <X size={20} aria-hidden />
        </button>
      )}
    </form>
  );
}

/**
 * Folha que sobe da borda de baixo, com conteúdo livre (a do `Menu` só tem itens). Fecha no fundo escurecido, no
 * Esc e no Voltar do Android (que chega como Esc).
 */
export function Sheet({ open, title, onClose, children }: { open: boolean; title: string; onClose: () => void; children: ReactNode }) {
  const panel = useRef<HTMLDivElement>(null);
  const onCloseRef = useRef(onClose);
  useEffect(() => {
    onCloseRef.current = onClose;
  });
  useEffect(() => {
    if (!open) return;
    const previous = document.activeElement as HTMLElement | null;
    panel.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      onCloseRef.current();
    };
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("keydown", onKey, true);
      previous?.focus?.();
    };
  }, [open]);
  if (!open) return null;
  return createPortal(
    <div className="fixed inset-0 z-[60] flex flex-col justify-end">
      <div className="p-enter absolute inset-0 bg-overlay" onClick={onClose} aria-hidden />
      <div ref={panel} role="dialog" aria-modal="true" aria-label={title} tabIndex={-1} className="p-sheet relative max-h-[85%] overflow-y-auto rounded-t-2xl border-t border-border bg-elevated px-4 pt-2 pb-5 shadow-overlay outline-none">
        <div className="mx-auto mb-1 h-1 w-8 rounded-full bg-border-control" aria-hidden />
        <p className="pt-2 pb-1 text-sm font-semibold text-muted">{title}</p>
        {children}
      </div>
    </div>,
    document.body,
  );
}
