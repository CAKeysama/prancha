import { Component, type ErrorInfo, type ReactNode } from "react";
import { describeError, logToFile } from "@prancha/shared/services/diagnostics";
import { reportError } from "@prancha/shared/services/telemetry";

type Scope = "app" | "screen" | "reader";

interface Props {
  scope: Scope;
  /** Quando algum item muda (a rota, por exemplo), a falha é esquecida e os filhos voltam a ser desenhados. */
  resetKeys?: readonly unknown[];
  /** Chamado em "Tentar de novo", antes de desenhar os filhos outra vez. */
  onReset?: () => void;
  fallback: (info: { error: Error; reset: () => void }) => ReactNode;
  children: ReactNode;
}

interface State {
  error: Error | null;
  keys: readonly unknown[] | undefined;
}

function changed(a: readonly unknown[] | undefined, b: readonly unknown[] | undefined) {
  if (a === b) return false;
  if (!a || !b || a.length !== b.length) return true;
  return a.some((item, i) => !Object.is(item, b[i]));
}

/**
 * Segura uma falha de renderização para que ela não derrube o app inteiro. Registra no arquivo local
 * (com a mensagem, filtrada pelo backend) e, só com a telemetria ligada, conta um código fixo.
 * Classe porque o React só oferece limites de erro assim.
 */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null, keys: this.props.resetKeys };

  static getDerivedStateFromError(error: unknown): Partial<State> {
    return { error: error instanceof Error ? error : new Error(describeError(error)) };
  }

  static getDerivedStateFromProps(props: Props, state: State): Partial<State> | null {
    if (!changed(props.resetKeys, state.keys)) return null;
    return state.error ? { error: null, keys: props.resetKeys } : { keys: props.resetKeys };
  }

  componentDidCatch(error: unknown, info: ErrorInfo) {
    const { scope } = this.props;
    try {
      reportError(scope === "reader" ? "reader" : "interface", scope, `render_${scope}`);
    } catch {
      /* a contagem nunca pode causar outra falha */
    }
    logToFile("error", scope, describeError(error), info.componentStack ?? undefined);
  }

  reset = () => {
    this.props.onReset?.();
    this.setState({ error: null });
  };

  render() {
    const { error } = this.state;
    return error ? this.props.fallback({ error, reset: this.reset }) : this.props.children;
  }
}
