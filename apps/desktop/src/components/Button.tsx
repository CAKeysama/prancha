import { forwardRef, type ButtonHTMLAttributes, type ReactNode } from "react";
import type { LucideIcon } from "lucide-react";
import { cn } from "./cn";
import { Spinner } from "./Feedback";
import { Tooltip } from "./Tooltip";
import { useCompact } from "../app/platform";

type Variant = "primary" | "secondary" | "danger" | "ghost";
type Size = "sm" | "md";

const VARIANTS: Record<Variant, string> = {
  primary:
    "bg-accent-emphasis text-on-emphasis border-transparent hover:brightness-110 active:brightness-95 disabled:opacity-60",
  secondary: "bg-surface text-fg border-border hover:bg-hover active:bg-active disabled:text-muted",
  danger:
    "bg-surface text-danger border-border hover:bg-danger-emphasis hover:text-on-emphasis hover:border-transparent disabled:opacity-60",
  ghost: "bg-transparent text-fg border-transparent hover:bg-hover active:bg-active disabled:text-muted",
};

const SIZES: Record<Size, string> = {
  // No celular o alvo de toque cresce: 40 e 36 px, perto dos 48 dp do Android contando o espaço em volta.
  sm: "h-7 px-2.5 text-sm gap-1.5 max-desk:h-9 max-desk:px-3",
  md: "h-8 px-3 text-base gap-2 max-desk:h-10 max-desk:px-4",
};

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: Size;
  icon?: LucideIcon;
  trailingIcon?: LucideIcon;
  loading?: boolean;
  /** Classe do ícone (cor, preenchimento, animação). */
  iconClassName?: string;
  /** Preenche o ícone com a cor do traço (estrela e sino ativos). */
  iconFilled?: boolean;
  onIconAnimationEnd?: () => void;
  /**
   * No celular, só o ícone ("tudo que der para ser só o botão fica só o botão"): o texto vira o nome acessível e
   * o tooltip. Use quando o ícone e o lugar já dizem o que o botão faz.
   */
  phoneIconOnly?: boolean;
  children?: ReactNode;
}

/** O texto de um botão, para virar o nome acessível quando só o ícone aparece. */
function textOf(node: ReactNode): string {
  if (typeof node === "string" || typeof node === "number") return String(node);
  if (Array.isArray(node)) return node.map(textOf).join("");
  return "";
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { variant = "secondary", size = "md", icon: Icon, trailingIcon: Trailing, loading, iconClassName, iconFilled, onIconAnimationEnd, phoneIconOnly, className, children, disabled, type, ...rest },
  ref,
) {
  const phone = useCompact();
  if (phoneIconOnly && phone && Icon) {
    const label = rest["aria-label"] ?? textOf(children);
    return (
      <IconButton
        ref={ref}
        icon={loading ? (SpinnerIcon as unknown as LucideIcon) : Icon}
        label={label}
        variant={variant}
        size={size}
        disabled={disabled || loading}
        aria-busy={loading || undefined}
        type={type}
        className={className}
        {...rest}
      />
    );
  }
  return (
    <button
      ref={ref}
      type={type ?? "button"}
      disabled={disabled || loading}
      aria-busy={loading || undefined}
      className={cn(
        "inline-flex shrink-0 items-center justify-center rounded-md border font-medium whitespace-nowrap",
        // Resposta no instante do clique (pointer-down), não só ao soltar.
        "transition-[background-color,color,border-color,filter,transform] duration-100 active:scale-[0.98] disabled:cursor-not-allowed disabled:active:scale-100",
        VARIANTS[variant],
        SIZES[size],
        className,
      )}
      {...rest}
    >
      {loading ? (
        <Spinner size={14} />
      ) : Icon ? (
        <Icon size={size === "sm" ? 14 : 16} aria-hidden className={iconClassName} fill={iconFilled ? "currentColor" : "none"} onAnimationEnd={onIconAnimationEnd} />
      ) : null}
      {children}
      {Trailing ? <Trailing size={14} aria-hidden className="text-muted" /> : null}
    </button>
  );
});

interface IconButtonProps extends Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children"> {
  icon: LucideIcon;
  /** Nome acessível e texto do tooltip. Obrigatório. */
  label: string;
  shortcut?: string;
  variant?: Variant;
  size?: Size;
  pressed?: boolean;
  tooltipSide?: "top" | "bottom";
  /** Espera do tooltip, no hover e no foco por teclado. Ver `TOOLTIP_DELAY_MS`. */
  tooltipDelay?: number;
}

export const IconButton = forwardRef<HTMLButtonElement, IconButtonProps>(function IconButton(
  { icon: Icon, label, shortcut, variant = "ghost", size = "md", pressed, className, tooltipSide = "bottom", tooltipDelay, type, ...rest },
  ref,
) {
  return (
    <Tooltip content={shortcut ? `${label} (${shortcut})` : label} side={tooltipSide} delay={tooltipDelay}>
      <button
        ref={ref}
        type={type ?? "button"}
        aria-label={label}
        aria-pressed={pressed}
        className={cn(
          "inline-flex shrink-0 items-center justify-center rounded-md border",
          // Os de destaque (só de ícone no celular) ficam com a cor da variante.
          (variant === "ghost" || variant === "secondary") && "text-muted hover:text-fg",
          "transition-colors duration-100 disabled:cursor-not-allowed disabled:opacity-50",
          size === "sm" ? "size-7 max-desk:size-9" : "size-8 max-desk:size-10",
          VARIANTS[variant],
          pressed && "bg-accent-subtle text-accent-fg hover:text-accent-fg",
          className,
        )}
        {...rest}
      >
        <Icon size={size === "sm" ? 15 : 17} aria-hidden />
      </button>
    </Tooltip>
  );
});

/** O Spinner no lugar do ícone, para o botão só de ícone que está carregando. */
function SpinnerIcon({ size }: { size?: number }) {
  return <Spinner size={size} />;
}
