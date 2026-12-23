import { forwardRef, useId, type InputHTMLAttributes, type ReactNode, type SelectHTMLAttributes, type TextareaHTMLAttributes } from "react";
import { Check } from "lucide-react";
import { cn } from "./cn";
import { HintText, useHint } from "./Hint";
import { useCompact } from "../app/platform";

const CONTROL =
  "w-full rounded-md border border-border-control bg-bg px-2.5 text-base text-fg placeholder:text-muted " +
  "focus-visible:outline-2 focus-visible:outline-accent focus-visible:outline-offset-0 focus-visible:border-accent " +
  "disabled:cursor-not-allowed disabled:opacity-60";

interface FieldProps {
  label: string;
  hint?: ReactNode;
  error?: string | null;
  badge?: ReactNode;
}

export const TextField = forwardRef<HTMLInputElement, FieldProps & InputHTMLAttributes<HTMLInputElement>>(
  function TextField({ label, hint, error, badge, className, id, ...rest }, ref) {
    const auto = useId();
    const inputId = id ?? auto;
    return (
      <div className={className}>
        <label htmlFor={inputId} className="mb-1 flex items-center gap-2 text-sm font-medium">
          {label}
          {badge}
        </label>
        <input
          ref={ref}
          id={inputId}
          aria-invalid={error ? true : undefined}
          aria-describedby={hint || error ? `${inputId}-hint` : undefined}
          className={cn(CONTROL, "h-8 max-desk:h-10", error && "border-danger")}
          {...rest}
        />
        {(error || hint) && (
          <p id={`${inputId}-hint`} className={cn("mt-1 text-xs", error ? "text-danger" : "text-muted")}>
            {error ?? hint}
          </p>
        )}
      </div>
    );
  },
);

export function TextArea({ label, hint, error, badge, className, id, ...rest }: FieldProps & TextareaHTMLAttributes<HTMLTextAreaElement>) {
  const auto = useId();
  const inputId = id ?? auto;
  return (
    <div className={className}>
      <label htmlFor={inputId} className="mb-1 flex items-center gap-2 text-sm font-medium">
        {label}
        {badge}
      </label>
      <textarea
        id={inputId}
        aria-invalid={error ? true : undefined}
        aria-describedby={hint || error ? `${inputId}-hint` : undefined}
        className={cn(CONTROL, "min-h-20 py-1.5", error && "border-danger")}
        {...rest}
      />
      {(error || hint) && (
        <p id={`${inputId}-hint`} className={cn("mt-1 text-xs", error ? "text-danger" : "text-muted")}>
          {error ?? hint}
        </p>
      )}
    </div>
  );
}

export function Select({
  label,
  hint,
  className,
  id,
  children,
  hideLabel,
  ...rest
}: FieldProps & SelectHTMLAttributes<HTMLSelectElement> & { hideLabel?: boolean }) {
  const auto = useId();
  const inputId = id ?? auto;
  const info = useHint(label, Boolean(hint));
  return (
    <div className={className}>
      <div className={hideLabel ? "sr-only" : "mb-1 flex items-center gap-1"}>
        <label htmlFor={inputId} className="block text-sm font-medium">
          {label}
        </label>
        {info.toggle}
      </div>
      <select id={inputId} aria-describedby={hint ? info.id : undefined} className={cn(CONTROL, "h-8 pr-7 max-desk:h-10")} {...rest}>
        {children}
      </select>
      {hint && (
        <HintText hint={info} className="mt-1 text-xs text-muted">
          {hint}
        </HintText>
      )}
    </div>
  );
}

export function Checkbox({
  label,
  description,
  checked,
  onChange,
  disabled,
  hideLabel,
}: {
  label: string;
  description?: ReactNode;
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
  hideLabel?: boolean;
}) {
  const id = useId();
  const info = useHint(label, Boolean(description) && !hideLabel);
  return (
    <div className="flex items-start gap-2.5">
      <span className="relative mt-0.5 inline-flex size-4 shrink-0">
        <input
          id={id}
          type="checkbox"
          checked={checked}
          disabled={disabled}
          onChange={(e) => onChange(e.target.checked)}
          aria-describedby={description ? info.id : undefined}
          className="peer size-4 appearance-none rounded-sm border border-border-control bg-bg checked:border-accent-emphasis checked:bg-accent-emphasis focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-accent disabled:opacity-50"
        />
        <Check
          size={12}
          strokeWidth={3}
          aria-hidden
          className="pointer-events-none absolute top-0.5 left-0.5 hidden text-on-emphasis peer-checked:block"
        />
      </span>
      <div className={hideLabel ? "sr-only" : "min-w-0"}>
        <label htmlFor={id} className="text-base leading-5">
          {label}
        </label>
        {info.toggle}
        {description && (
          <span id={info.id} hidden={info.hidden} className="mt-0.5 block text-sm text-muted">
            {description}
          </span>
        )}
      </div>
    </div>
  );
}

/** Setas movem a escolha num grupo de rádio, como nos controles nativos. */
function radioKeys<T extends string>(e: React.KeyboardEvent<HTMLElement>, options: { value: T }[], value: T, onChange: (v: T) => void) {
  const i = options.findIndex((o) => o.value === value);
  let next = -1;
  if (e.key === "ArrowRight" || e.key === "ArrowDown") next = (i + 1) % options.length;
  if (e.key === "ArrowLeft" || e.key === "ArrowUp") next = (i - 1 + options.length) % options.length;
  if (next < 0) return;
  e.preventDefault();
  onChange(options[next]!.value);
  e.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]')[next]?.focus();
}

interface SegmentOption<T extends string> {
  value: T;
  label: string;
  icon?: React.ComponentType<{ size?: number; "aria-hidden"?: boolean }>;
}

/** Grupo de opções exclusivas (radiogroup) com aparência de controle segmentado. */
export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
  hideLabel,
  size = "md",
  compactLabels,
  iconsOnly,
}: {
  label: string;
  value: T;
  options: SegmentOption<T>[];
  onChange: (v: T) => void;
  hideLabel?: boolean;
  size?: "sm" | "md";
  /** Em janelas estreitas, mostra só os ícones (o texto continua para leitores de tela). */
  compactLabels?: boolean;
  /** Só os ícones, em qualquer largura (o texto continua para leitores de tela e no tooltip). */
  iconsOnly?: boolean;
}) {
  const id = useId();
  return (
    <div>
      <span id={id} className={hideLabel ? "sr-only" : "mb-1 block text-sm font-medium"}>
        {label}
      </span>
      <div
        role="radiogroup"
        aria-labelledby={id}
        className={cn("inline-flex rounded-md border border-border bg-surface p-0.5", compactLabels ? "flex-nowrap" : "flex-wrap")}
        onKeyDown={(e) => radioKeys(e, options, value, onChange)}
      >
        {options.map((o) => {
          const selected = o.value === value;
          const Icon = o.icon;
          return (
            <button
              key={o.value}
              type="button"
              role="radio"
              aria-checked={selected}
              tabIndex={selected ? 0 : -1}
              onClick={() => onChange(o.value)}
              title={iconsOnly && Icon ? o.label : undefined}
              className={cn(
                "inline-flex items-center gap-1.5 rounded-[5px] px-2.5 font-medium transition-colors",
                size === "sm" ? "h-6 text-sm max-desk:h-8" : "h-7 text-base max-desk:h-9",
                selected ? "bg-elevated text-fg shadow-[0_0_0_1px_var(--color-border)]" : "text-muted hover:text-fg",
              )}
            >
              {Icon && <Icon size={14} aria-hidden />}
              <span className={iconsOnly && Icon ? "sr-only" : compactLabels && Icon ? "max-md:sr-only" : undefined}>{o.label}</span>
              {selected && <span className="sr-only"> (selecionado)</span>}
            </button>
          );
        })}
      </div>
    </div>
  );
}

export function Switch({
  label,
  description,
  checked,
  onChange,
}: {
  label: string;
  description?: ReactNode;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  const id = useId();
  const info = useHint(label, Boolean(description));
  return (
    <div className="flex items-start justify-between gap-4">
      <div>
        <label htmlFor={id} className="text-base font-medium">
          {label}
        </label>
        {info.toggle}
        {description && (
          <HintText hint={info} className="text-sm text-muted">
            {description}
          </HintText>
        )}
      </div>
      <button
        id={id}
        type="button"
        role="switch"
        aria-checked={checked}
        aria-describedby={description ? info.id : undefined}
        onClick={() => onChange(!checked)}
        className={cn(
          "relative mt-0.5 inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors",
          checked ? "border-transparent bg-accent-emphasis" : "border-border-control bg-surface",
        )}
      >
        <span
          className={cn(
            "inline-block size-3.5 rounded-full transition-transform",
            checked ? "translate-x-4.5 bg-on-emphasis" : "translate-x-0.5 bg-muted",
          )}
        />
        <span className="sr-only">{checked ? "Ativado" : "Desativado"}</span>
      </button>
    </div>
  );
}

/** Controle deslizante com rótulo e o valor escrito ao lado (o leitor de tela anuncia o texto, não só o número). */
export function Slider({
  label,
  value,
  onChange,
  onCommit,
  min = 0,
  max = 100,
  step = 1,
  disabled,
  valueText,
  hideLabel,
  className,
}: {
  label: string;
  value: number;
  /** A cada movimento: atualiza a tela. */
  onChange: (v: number) => void;
  /** Ao soltar (ou pelo teclado): o valor final, para salvar ou tocar um exemplo. */
  onCommit?: (v: number) => void;
  min?: number;
  max?: number;
  step?: number;
  disabled?: boolean;
  valueText?: string;
  hideLabel?: boolean;
  className?: string;
}) {
  const id = useId();
  const fill = `${((value - min) / (max - min)) * 100}%`;
  return (
    <div className={cn("flex items-center gap-3", className)}>
      <label htmlFor={id} className={hideLabel ? "sr-only" : "shrink-0 text-sm font-medium"}>
        {label}
      </label>
      <input
        id={id}
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        aria-valuetext={valueText}
        onChange={(e) => onChange(Number(e.target.value))}
        onPointerUp={(e) => onCommit?.(Number((e.target as HTMLInputElement).value))}
        onKeyUp={(e) => {
          // Só as teclas que mudam o valor: o Tab que traz o foco até aqui não conta.
          if (/^(Arrow|Page|Home|End)/.test(e.key)) onCommit?.(Number((e.target as HTMLInputElement).value));
        }}
        className="p-range min-w-0 flex-1"
        style={{ "--p-fill": fill } as React.CSSProperties}
      />
      <span aria-hidden className="w-10 shrink-0 text-right text-sm text-muted tabular-nums">
        {valueText ?? value}
      </span>
    </div>
  );
}

export interface ChoiceOption<T extends string> {
  value: T;
  label: string;
  description?: string;
  /** Amostra acima do rótulo: um desenho, um trecho de texto na própria fonte. */
  visual?: ReactNode;
  /** Atributos do cartão, por exemplo `data-font-preview` para mostrar a opção na própria fonte. */
  attrs?: Record<`data-${string}`, string>;
}

/** Escolha exclusiva em cartões (radiogroup), para quando a opção precisa ser vista antes de escolhida. */
export function ChoiceCards<T extends string>({
  label,
  value,
  options,
  onChange,
  hideLabel,
  className,
}: {
  label: string;
  value: T;
  options: ChoiceOption<T>[];
  onChange: (v: T) => void;
  hideLabel?: boolean;
  /** Grade dos cartões (colunas). */
  className?: string;
}) {
  const id = useId();
  // No celular o cartão mostra só a opção (a amostra e o nome); a descrição fica para o leitor de tela.
  const phone = useCompact();
  return (
    <div>
      <span id={id} className={hideLabel ? "sr-only" : "mb-2 block text-sm font-medium"}>
        {label}
      </span>
      <div role="radiogroup" aria-labelledby={id} className={cn("grid gap-2", className)} onKeyDown={(e) => radioKeys(e, options, value, onChange)}>
        {options.map((o) => {
          const selected = o.value === value;
          return (
            <button
              key={o.value}
              type="button"
              role="radio"
              aria-checked={selected}
              tabIndex={selected ? 0 : -1}
              onClick={() => onChange(o.value)}
              {...o.attrs}
              className={cn(
                "group relative flex flex-col gap-2 rounded-lg border p-2.5 text-left transition-colors",
                selected ? "border-accent bg-accent-subtle" : "border-border bg-surface hover:border-border-control",
              )}
            >
              {o.visual}
              <span className="flex items-start justify-between gap-2">
                <span className="min-w-0">
                  <span className="block text-base font-medium text-fg">{o.label}</span>
                  {o.description && <span className={phone ? "sr-only" : "mt-0.5 block text-sm text-muted"}>{o.description}</span>}
                </span>
                <span
                  aria-hidden
                  className={cn(
                    "mt-0.5 grid size-4 shrink-0 place-items-center rounded-full border transition-colors",
                    selected ? "border-transparent bg-accent-emphasis text-on-emphasis" : "border-border-control",
                  )}
                >
                  {selected && <Check size={11} strokeWidth={3} />}
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
