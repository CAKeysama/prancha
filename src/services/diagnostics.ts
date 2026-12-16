// Registro local de falhas da interface. Vai para o mesmo arquivo do backend (`<dados>/logs/prancha.log`),
// que filtra caminhos, endereços e segredos e limita a quantidade por minuto. Nada sai do computador.
// Nunca lança e nunca espera: registrar uma falha não pode causar outra.
import { useSyncExternalStore } from "react";
import type { DiagnosticsStatus } from "../domain/types";
import { api } from "./api";

export type LogScope = "app" | "screen" | "reader" | "window" | "promise" | "page";
type Level = "error" | "warn" | "info";

const MAX_PAGE_KEYS = 200;

export function logToFile(level: Level, scope: LogScope, message: string, detail?: string) {
  try {
    api.diagnosticsLog(level, scope, message, detail).catch(() => undefined);
  } catch {
    /* sem backend (ainda carregando ou fechando): a falha fica só no console */
  }
}

export function describeError(reason: unknown): string {
  if (reason instanceof Error) return `${reason.name}: ${reason.message}`;
  if (typeof reason === "string") return reason;
  if (reason && typeof reason === "object" && "message" in reason) return String((reason as { message: unknown }).message);
  return "motivo desconhecido";
}

function stackOf(reason: unknown): string | undefined {
  return reason instanceof Error ? reason.stack : undefined;
}

/** Erros que escaparam da renderização. Independente de `installGlobalErrorReporting`, que só conta códigos. */
export function installDiagnostics(target: Window = window) {
  const onError = (e: ErrorEvent) => logToFile("error", "window", e.message || describeError(e.error), stackOf(e.error));
  const onRejection = (e: PromiseRejectionEvent) => logToFile("error", "promise", describeError(e.reason), stackOf(e.reason));
  target.addEventListener("error", onError);
  target.addEventListener("unhandledrejection", onRejection);
  return () => {
    target.removeEventListener("error", onError);
    target.removeEventListener("unhandledrejection", onRejection);
  };
}

// Uma linha por código de falha em cada capítulo ou HQ: a rolagem pede várias páginas da mesma fonte quebrada.
const pageFailures = new Set<string>();

/** Só o tipo de página e o código da falha, nunca o endereço. */
export function logPageFailure(url: string, code: string) {
  let kind = "page";
  let owner = "";
  try {
    const parts = new URL(url).pathname.split("/").filter(Boolean);
    kind = parts[0] ?? kind;
    owner = parts[1] ?? "";
  } catch {
    /* endereço estranho: conta como página comum */
  }
  const key = `${kind}/${owner}/${code}`;
  if (pageFailures.has(key)) return;
  if (pageFailures.size >= MAX_PAGE_KEYS) pageFailures.clear();
  pageFailures.add(key);
  logToFile("warn", "page", `${kind === "online-page" ? "página de capítulo online" : "página"} não carregou: ${code}`);
}

// O estado é pedido uma vez por abertura: o aviso de sessão interrompida só vem na primeira resposta.
let status: Promise<DiagnosticsStatus | null> | null = null;

export function diagnosticsStatus(): Promise<DiagnosticsStatus | null> {
  status ??= api
    .diagnosticsStatus()
    .then((s) => {
      if (s?.e2eFault) setFault(s.e2eFault);
      return s ?? null;
    })
    .catch(() => null);
  return status;
}

export type CopyResult = { copied: true } | { copied: false; text: string };

/** Lança se o relatório não puder ser montado; se só a área de transferência falhar, devolve o texto. */
export async function copyDiagnosticsReport(): Promise<CopyResult> {
  const text = await api.diagnosticsReport();
  try {
    await navigator.clipboard.writeText(text);
    return { copied: true };
  } catch {
    return { copied: false, text };
  }
}

// Falha provocada pelos testes E2E (PRANCHA_E2E_FAULT). Na compilação normal o backend nunca a informa.
let fault: "screen" | "reader" | null = null;
const faultListeners = new Set<() => void>();

function setFault(next: "screen" | "reader" | null) {
  fault = next;
  faultListeners.forEach((l) => l());
}

export function clearFault() {
  if (fault) setFault(null);
}

function subscribeFault(listener: () => void) {
  faultListeners.add(listener);
  return () => faultListeners.delete(listener);
}

export function useFault(): "screen" | "reader" | null {
  return useSyncExternalStore(subscribeFault, () => fault);
}

export function resetDiagnosticsClient() {
  pageFailures.clear();
  status = null;
  fault = null;
}
