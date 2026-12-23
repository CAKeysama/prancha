import { useId, useState, type ReactNode } from "react";
import { Info } from "lucide-react";
import { useCompact } from "../app/platform";
import { cn } from "./cn";

// Regra do Gustavo para o celular: "só mostra o que o user quer ver". As explicações dos controles e das telas
// ficam atrás de um ⓘ ao lado do rótulo e só aparecem quando a pessoa toca nele. No desktop, que tem espaço,
// continuam escritas embaixo do rótulo, como sempre.

export interface Hint {
  /** `id` do texto, para o `aria-describedby` do controle (o leitor de tela lê mesmo com o texto recolhido). */
  id: string;
  /** No celular, até a pessoa tocar no ⓘ. */
  hidden: boolean;
  /** O ⓘ, para ir logo depois do rótulo. `null` no desktop ou sem explicação. */
  toggle: ReactNode;
}

export function useHint(label: string, has: boolean): Hint {
  const phone = useCompact();
  const [open, setOpen] = useState(false);
  const id = useId();
  const collapsible = phone && has;
  return {
    id,
    hidden: collapsible && !open,
    toggle: collapsible ? <HintButton label={label} open={open} controls={id} onToggle={() => setOpen((o) => !o)} /> : null,
  };
}

function HintButton({ label, open, controls, onToggle }: { label: string; open: boolean; controls: string; onToggle: () => void }) {
  return (
    <button
      type="button"
      aria-label={`Sobre: ${label}`}
      aria-expanded={open}
      aria-controls={controls}
      onClick={(e) => {
        // Dentro de um <label> ou de um cartão clicável, o toque abre só a explicação.
        e.preventDefault();
        e.stopPropagation();
        onToggle();
      }}
      className={cn(
        "-my-2 inline-grid size-8 shrink-0 place-items-center rounded-full align-middle transition-colors active:bg-active",
        open ? "text-accent-fg" : "text-muted",
      )}
    >
      <Info size={16} aria-hidden />
    </button>
  );
}

/** O texto da explicação: no celular fica recolhido até a pessoa tocar no ⓘ. */
export function HintText({ hint, className, children }: { hint: Hint; className?: string; children: ReactNode }) {
  return (
    <p id={hint.id} hidden={hint.hidden} className={className}>
      {children}
    </p>
  );
}

/** Título com o ⓘ ao lado (no celular) e a explicação embaixo. */
export function TitledHint({
  title,
  titleId,
  titleClassName = "font-medium",
  className = "text-sm text-muted",
  children,
}: {
  title: string;
  /** `id` do título, para um `aria-labelledby` de fora. */
  titleId?: string;
  titleClassName?: string;
  className?: string;
  children?: ReactNode;
}) {
  const hint = useHint(title, Boolean(children));
  return (
    <>
      <p id={titleId} className={titleClassName}>
        {title}
        {hint.toggle}
      </p>
      {children && (
        <HintText hint={hint} className={className}>
          {children}
        </HintText>
      )}
    </>
  );
}
