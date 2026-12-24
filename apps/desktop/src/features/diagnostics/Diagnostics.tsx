// Telas de falha, aviso de sessão interrompida e cópia do relatório de diagnóstico.
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowLeft, ClipboardCopy, RotateCw, TriangleAlert } from "lucide-react";
import { Button } from "../../components/Button";
import { Dialog } from "../../components/Dialog";
import { ErrorState } from "../../components/Feedback";
import { useToast } from "../../components/Toast";
import { errorMessage } from "@prancha/shared/services/api";
import { copyDiagnosticsReport, diagnosticsStatus, useFault } from "@prancha/shared/services/diagnostics";

const COPIED = "Relatório copiado. Nada foi enviado.";
const MESSAGE_MAX = 300;

/** Mensagem curta para a tela: o texto inteiro fica no registro. */
function shortMessage(error: Error) {
  const text = error.message || error.name || "Erro desconhecido.";
  return text.length > MESSAGE_MAX ? `${text.slice(0, MESSAGE_MAX)}…` : text;
}

/** Texto do relatório para selecionar à mão, quando a área de transferência recusa. */
function ReportTextDialog({ text, onClose }: { text: string | null; onClose: () => void }) {
  return (
    <Dialog
      open={text !== null}
      title="Relatório de diagnóstico"
      description="Não foi possível copiar sozinho. Selecione o texto e copie com Ctrl+C. Nada foi enviado."
      onClose={onClose}
      size="lg"
      footer={<Button onClick={onClose}>Fechar</Button>}
    >
      <textarea
        readOnly
        aria-label="Texto do relatório de diagnóstico"
        value={text ?? ""}
        onFocus={(e) => e.currentTarget.select()}
        data-autofocus
        className="h-80 w-full resize-none rounded-md border border-border-control bg-surface p-2 font-mono text-xs"
      />
    </Dialog>
  );
}

/** Copia o relatório. `dialog` precisa estar na tela para a seleção manual. */
export function useCopyReport() {
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const [manual, setManual] = useState<string | null>(null);
  const copy = useCallback(async () => {
    setBusy(true);
    try {
      const result = await copyDiagnosticsReport();
      if (result.copied) toast.success(COPIED);
      else setManual(result.text);
    } catch (e) {
      toast.error("Não foi possível montar o relatório", errorMessage(e));
    } finally {
      setBusy(false);
    }
  }, [toast]);
  const dialog = <ReportTextDialog text={manual} onClose={() => setManual(null)} />;
  return { copy, busy, dialog };
}

export function CopyReportButton({ children = "Copiar relatório", phoneIconOnly }: { children?: ReactNode; phoneIconOnly?: boolean }) {
  const { copy, busy, dialog } = useCopyReport();
  return (
    <>
      <Button phoneIconOnly={phoneIconOnly} icon={ClipboardCopy} loading={busy} onClick={() => void copy()}>
        {children}
      </Button>
      {dialog}
    </>
  );
}

export function ScreenFailure({ error, reset, back }: { error: Error; reset: () => void; back: () => void }) {
  return (
    <div className="flex h-full items-center justify-center p-6">
      <ErrorState
        title="Esta tela teve um problema"
        message={shortMessage(error)}
        action={
          <div className="flex flex-wrap gap-2">
            <Button variant="primary" icon={RotateCw} onClick={reset}>
              Tentar de novo
            </Button>
            <Button icon={ArrowLeft} onClick={back}>
              Voltar
            </Button>
            <CopyReportButton />
          </div>
        }
      />
    </div>
  );
}

export function ReaderFailure({ error, reset, back }: { error: Error; reset: () => void; back: () => void }) {
  return (
    <div role="alert" className="flex h-full flex-col items-center justify-center gap-3 bg-reader p-6 text-center text-fg">
      <TriangleAlert size={28} className="text-attention" aria-hidden />
      <h1 className="text-lg font-semibold">Não foi possível continuar a leitura</h1>
      <p className="max-w-md text-sm text-muted">{shortMessage(error)}</p>
      <p className="max-w-md text-sm text-muted">A posição de leitura até aqui ficou salva.</p>
      <div className="mt-2 flex flex-wrap justify-center gap-2">
        <Button variant="primary" icon={ArrowLeft} onClick={back}>
          Voltar
        </Button>
        <Button icon={RotateCw} onClick={reset}>
          Tentar de novo
        </Button>
        <CopyReportButton />
      </div>
    </div>
  );
}

/**
 * Por fora de todos os provedores: nada de contexto (aviso, tema, navegação). Só o essencial,
 * com as classes de cor já carregadas pela folha de estilos.
 */
export function RootFailure() {
  const [copy, setCopy] = useState<"idle" | "busy" | "copied" | "failed">("idle");
  const [manual, setManual] = useState<string | null>(null);
  const run = async () => {
    setCopy("busy");
    try {
      const result = await copyDiagnosticsReport();
      if (result.copied) setCopy("copied");
      else {
        setManual(result.text);
        setCopy("idle");
      }
    } catch {
      setCopy("failed");
    }
  };
  return (
    <div role="alert" className="flex h-full flex-col items-center justify-center gap-3 bg-bg p-6 text-center text-fg">
      <TriangleAlert size={28} className="text-danger" aria-hidden />
      <h1 className="text-lg font-semibold">O Prancha teve um problema</h1>
      <p className="max-w-md text-sm text-muted">Sua biblioteca e o progresso de leitura não foram afetados. Recarregar costuma resolver.</p>
      <div className="mt-2 flex flex-wrap justify-center gap-2">
        <Button variant="primary" icon={RotateCw} onClick={() => window.location.reload()}>
          Recarregar o Prancha
        </Button>
        <Button icon={ClipboardCopy} loading={copy === "busy"} onClick={() => void run()}>
          Copiar relatório
        </Button>
      </div>
      <p aria-live="polite" className="min-h-5 text-sm text-muted">
        {copy === "copied" ? COPIED : copy === "failed" ? "Não foi possível montar o relatório." : ""}
      </p>
      {manual !== null && (
        <textarea
          readOnly
          aria-label="Texto do relatório de diagnóstico"
          value={manual}
          onFocus={(e) => e.currentTarget.select()}
          className="h-64 w-full max-w-2xl resize-none rounded-md border border-border-control bg-surface p-2 text-left font-mono text-xs"
        />
      )}
    </div>
  );
}

/** Uma vez por abertura: avisa que a sessão anterior não fechou normalmente. Sem modal. */
export function DiagnosticsNotice() {
  const toast = useToast();
  const { copy, dialog } = useCopyReport();
  const latest = useRef({ toast, copy });
  useEffect(() => {
    latest.current = { toast, copy };
  });
  const shown = useRef(false);
  useEffect(() => {
    void diagnosticsStatus().then((s) => {
      if (!s?.previousRunCrashed || shown.current) return;
      shown.current = true;
      latest.current.toast.show({
        tone: "info",
        title: "O Prancha fechou de forma inesperada da última vez.",
        message: "Se acontecer de novo, o relatório ajuda a encontrar a causa.",
        action: { label: "Copiar relatório", onClick: () => void latest.current.copy() },
      });
    });
  }, []);
  return dialog;
}

/** Só nos testes E2E (PRANCHA_E2E_FAULT): falha de propósito na tela indicada, até "Tentar de novo". */
export function FaultProbe({ scope }: { scope: "screen" | "reader" }) {
  const fault = useFault();
  if (fault === scope) throw new Error(`falha de teste (${scope})`);
  return null;
}
