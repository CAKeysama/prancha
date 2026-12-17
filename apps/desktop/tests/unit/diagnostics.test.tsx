// Limites de erro, registro local de falhas da interface e relatório de diagnóstico.
// O backend (diagnostics.rs) tem os próprios testes; aqui ele é simulado por mockIPC.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { useEffect } from "react";
import { App } from "../../src/app/App";
import { ErrorBoundary } from "../../src/components/ErrorBoundary";
import { ToastProvider } from "../../src/components/Toast";
import { CopyReportButton, RootFailure } from "../../src/features/diagnostics/Diagnostics";
import { useProgressSaver } from "../../src/features/reader/useProgressSaver";
import { installDiagnostics, logPageFailure } from "@prancha/shared/services/diagnostics";
import { setTelemetryEnabled } from "@prancha/shared/services/telemetry";

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let settings: Record<string, unknown>;
let crashed: boolean;
let e2eFault: string | undefined;

const REPORT = "Relatório de diagnóstico do Prancha\nVersão: 0.14.0";

beforeEach(() => {
  calls = [];
  settings = { onboarding: { status: "completed", step: 4, comicId: null } };
  crashed = false;
  e2eFault = undefined;
  mockWindows("main");
  mockIPC(
    (cmd, payload) => {
      const args = (payload ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args });
      switch (cmd) {
        case "get_settings":
          return settings;
        case "set_setting":
          settings[args.key as string] = args.value;
          return null;
        case "get_home":
          return { total: 0, continueReading: [], recentlyAdded: [], favorites: [], recentlyOpened: [] };
        case "list_comics":
        case "list_collections":
        case "pending_pdf_covers":
          return [];
        case "get_app_info":
          return { version: "0.14.0", tauriVersion: "2", schemaVersion: 11 };
        case "diagnostics_status":
          return { previousRunCrashed: crashed, verbose: false, ...(e2eFault ? { e2eFault } : {}) };
        case "diagnostics_report":
          return REPORT;
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
});

afterEach(() => {
  cleanup();
  clearMocks();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const logged = () => calls.filter((c) => c.cmd === "diagnostics_log").map((c) => c.args);
const counted = () => calls.filter((c) => c.cmd === "telemetry_record");

function Boom({ message = "quebrou" }: { message?: string }): never {
  throw new Error(message);
}

/** Silencia o aviso do React sobre o erro capturado, que é esperado nestes casos. */
function quietReactErrors() {
  vi.spyOn(console, "error").mockImplementation(() => undefined);
}

describe("ErrorBoundary", () => {
  it("mostra a tela de falha e registra uma vez, com o escopo certo", async () => {
    quietReactErrors();
    render(
      <ErrorBoundary scope="screen" fallback={({ error }) => <p>falhou: {error.message}</p>}>
        <Boom />
      </ErrorBoundary>,
    );
    expect(screen.getByText("falhou: quebrou")).toBeInTheDocument();
    await waitFor(() => expect(logged()).toHaveLength(1));
    expect(logged()[0]).toMatchObject({ level: "error", scope: "screen", message: "Error: quebrou" });
  });

  it("só conta na telemetria quando ela está ligada, e só com o código fixo", async () => {
    quietReactErrors();
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    try {
      const { unmount } = render(
        <ErrorBoundary scope="reader" fallback={() => <p>falhou</p>}>
          <Boom />
        </ErrorBoundary>,
      );
      await act(async () => vi.advanceTimersByTime(10_000));
      expect(counted()).toHaveLength(0);
      unmount();

      setTelemetryEnabled(true);
      render(
        <ErrorBoundary scope="reader" fallback={() => <p>falhou</p>}>
          <Boom message="segredo do usuário" />
        </ErrorBoundary>,
      );
      await act(async () => vi.advanceTimersByTime(10_000));
      expect(counted()).toHaveLength(1);
      const events = counted()[0]!.args.events as Array<Record<string, unknown>>;
      expect(events[0]).toMatchObject({ type: "error", category: "reader", component: "reader", code: "render_reader" });
      expect(JSON.stringify(events)).not.toContain("segredo");
    } finally {
      vi.useRealTimers();
    }
  });

  it("esquece a falha quando um item de resetKeys muda", () => {
    quietReactErrors();
    const view = (route: string, broken: boolean) => (
      <ErrorBoundary scope="screen" resetKeys={[route]} fallback={() => <p>falhou</p>}>
        {broken ? <Boom /> : <p>tela {route}</p>}
      </ErrorBoundary>
    );
    const { rerender } = render(view("a", true));
    expect(screen.getByText("falhou")).toBeInTheDocument();
    rerender(view("a", false));
    expect(screen.getByText("falhou")).toBeInTheDocument();
    rerender(view("b", false));
    expect(screen.getByText("tela b")).toBeInTheDocument();
  });

  it("Tentar de novo chama onReset e desenha os filhos outra vez", async () => {
    quietReactErrors();
    let broken = true;
    const onReset = vi.fn(() => {
      broken = false;
    });
    function Maybe() {
      if (broken) throw new Error("ainda não");
      return <p>voltou</p>;
    }
    render(
      <ErrorBoundary scope="screen" onReset={onReset} fallback={({ reset }) => <button onClick={reset}>Tentar de novo</button>}>
        <Maybe />
      </ErrorBoundary>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(onReset).toHaveBeenCalledOnce();
    expect(screen.getByText("voltou")).toBeInTheDocument();
  });

  it("o progresso do leitor é salvo quando o limite derruba a árvore do leitor", async () => {
    quietReactErrors();
    const save = vi.fn(async () => undefined);
    function Reader({ broken }: { broken: boolean }) {
      const { schedule } = useProgressSaver(save, 20);
      useEffect(() => schedule(7, 0.5, 60_000), [schedule]);
      return broken ? <Boom message="leitor quebrou" /> : <p>lendo</p>;
    }
    const view = (broken: boolean) => (
      <ErrorBoundary scope="reader" fallback={() => <p>Não foi possível continuar a leitura</p>}>
        <Reader broken={broken} />
      </ErrorBoundary>
    );
    const { rerender } = render(view(false));
    expect(save).not.toHaveBeenCalled();
    rerender(view(true));
    expect(await screen.findByText("Não foi possível continuar a leitura")).toBeInTheDocument();
    await waitFor(() => expect(save).toHaveBeenCalledWith(7, 20, 0.5));
  });
});

describe("App com limite de tela", () => {
  it("a barra lateral continua quando a tela falha; Tentar de novo volta a desenhar", async () => {
    quietReactErrors();
    e2eFault = "screen";
    const user = userEvent.setup();
    render(<App />);
    expect(await screen.findByText("Esta tela teve um problema")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Configurações" })).toBeInTheDocument();
    await waitFor(() => expect(logged().some((l) => l.scope === "screen")).toBe(true));

    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(screen.queryByText("Esta tela teve um problema")).not.toBeInTheDocument();
  });

  it("avisa uma vez que a sessão anterior não fechou normalmente", async () => {
    crashed = true;
    render(<App />);
    expect(await screen.findByText("O Prancha fechou de forma inesperada da última vez.")).toBeInTheDocument();
    expect(calls.filter((c) => c.cmd === "diagnostics_status")).toHaveLength(1);
  });

  it("sem falha anterior, nada aparece", async () => {
    render(<App />);
    await waitFor(() => expect(calls.some((c) => c.cmd === "diagnostics_status")).toBe(true));
    expect(screen.queryByText("O Prancha fechou de forma inesperada da última vez.")).not.toBeInTheDocument();
  });

  it("Configurações › Geral tem o grupo Diagnóstico e o registro detalhado grava a chave", async () => {
    const user = userEvent.setup();
    render(<App />);
    await user.click(await screen.findByRole("button", { name: "Configurações" }));
    const nav = await screen.findByRole("navigation", { name: "Categorias das configurações" });
    await user.click(within(nav).getByRole("button", { name: "Geral" }));
    const group = screen.getByRole("group", { name: "Diagnóstico" });
    expect(within(group).getByRole("button", { name: "Copiar relatório" })).toBeInTheDocument();
    await user.click(within(group).getByRole("button", { name: "Abrir pasta de registros" }));
    expect(calls.some((c) => c.cmd === "diagnostics_open_logs")).toBe(true);
    await user.click(within(group).getByRole("switch", { name: "Registro detalhado" }));
    await waitFor(() => expect(settings["diagnostics.verbose"]).toBe(true));
  });
});

describe("installDiagnostics", () => {
  it("erros e promessas rejeitadas vão para o registro; a função devolvida remove os ouvintes", async () => {
    const target = new EventTarget() as unknown as Window;
    const remove = installDiagnostics(target);
    target.dispatchEvent(Object.assign(new Event("error"), { message: "x is not a function", error: new TypeError("x is not a function") }));
    const rejection = Object.assign(new Event("unhandledrejection"), { reason: new Error("sem resposta") });
    target.dispatchEvent(rejection);
    await waitFor(() => expect(logged()).toHaveLength(2));
    expect(logged()[0]).toMatchObject({ level: "error", scope: "window", message: "x is not a function" });
    expect(logged()[1]).toMatchObject({ level: "error", scope: "promise", message: "Error: sem resposta" });

    remove();
    target.dispatchEvent(Object.assign(new Event("error"), { message: "depois" }));
    await new Promise((r) => setTimeout(r, 20));
    expect(logged()).toHaveLength(2);
  });
});

describe("logPageFailure", () => {
  it("uma linha por código em cada capítulo, sem o endereço", async () => {
    logPageFailure("http://prancha.localhost/online-page/12/0", "source_unavailable");
    logPageFailure("http://prancha.localhost/online-page/12/1?r=5", "source_unavailable");
    logPageFailure("http://prancha.localhost/online-page/12/2", "page_not_found");
    logPageFailure("http://prancha.localhost/online-page/13/0", "source_unavailable");
    await waitFor(() => expect(logged()).toHaveLength(3));
    for (const line of logged()) {
      expect(line.scope).toBe("page");
      expect(String(line.message)).not.toContain("localhost");
    }
  });
});

describe("Copiar relatório", () => {
  it("copia e avisa que nada foi enviado", async () => {
    const writeText = vi.fn(async () => undefined);
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    render(
      <ToastProvider>
        <CopyReportButton />
      </ToastProvider>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Copiar relatório" }));
    expect(writeText).toHaveBeenCalledWith(REPORT);
    expect(await screen.findByText("Relatório copiado. Nada foi enviado.")).toBeInTheDocument();
  });

  it("se a área de transferência recusa, mostra o texto para selecionar", async () => {
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText: vi.fn(async () => Promise.reject(new Error("negado"))) } });
    render(
      <ToastProvider>
        <CopyReportButton />
      </ToastProvider>,
    );
    await userEvent.click(screen.getByRole("button", { name: "Copiar relatório" }));
    const text = await screen.findByRole("textbox", { name: "Texto do relatório de diagnóstico" });
    expect(text).toHaveValue(REPORT);
    expect(text).toHaveAttribute("readonly");
  });

  it("a tela de falha da raiz funciona sem nenhum provedor", async () => {
    const writeText = vi.fn(async () => undefined);
    vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
    render(<RootFailure />);
    expect(screen.getByRole("button", { name: "Recarregar o Prancha" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Copiar relatório" }));
    expect(await screen.findByText("Relatório copiado. Nada foi enviado.")).toBeInTheDocument();
  });
});
