// Cópias de segurança: exportar, restaurar (de arquivo, de cópia automática ou arrastando o arquivo para a janela)
// e o aviso depois de uma restauração. A troca dos dados acontece no backend, na abertura seguinte.
import { HintText, TitledHint, useHint } from "../../components/Hint";
import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import { ArchiveRestore, DatabaseBackup, FolderOpen, RotateCcw, TriangleAlert } from "lucide-react";
import { Button } from "../../components/Button";
import { Dialog } from "../../components/Dialog";
import { ErrorState, Spinner } from "../../components/Feedback";
import { useToast } from "../../components/Toast";
import { formatBytes, formatDate } from "@prancha/shared/domain/progress";
import type { BackupCopy, BackupPreview, BackupSource } from "@prancha/shared/domain/types";
import { api, errorMessage } from "@prancha/shared/services/api";

export const BACKUP_EXTENSION = ".prancha-backup";

export const isBackupFile = (path: string) => path.toLowerCase().endsWith(BACKUP_EXTENSION);

const KIND_LABELS: Record<BackupCopy["kind"], string> = {
  migration: "Antes de uma atualização",
  daily: "Diária",
  restore: "Antes de uma restauração",
};

// Um pedido de restauração por vez, venha das configurações ou de um arquivo solto na janela.
let request: BackupSource | null = null;
const listeners = new Set<() => void>();

export function openRestore(source: BackupSource) {
  request = source;
  listeners.forEach((l) => l());
}

function closeRestore() {
  request = null;
  listeners.forEach((l) => l());
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function resetBackupClient() {
  request = null;
}

function plural(n: number, one: string, many: string) {
  return `${n.toLocaleString("pt-BR")} ${n === 1 ? one : many}`;
}

function PreviewBody({ preview }: { preview: BackupPreview }) {
  const { counts } = preview;
  return (
    <div className="space-y-3 text-sm">
      <p>
        {preview.kind === "auto" ? "Cópia automática" : "Backup"} de <strong>{formatDate(preview.createdAt)}</strong>
        {preview.appVersion && <> · Prancha {preview.appVersion}</>}
      </p>
      <dl className="grid grid-cols-2 gap-2">
        {[
          ["HQs", counts.comics],
          ["Obras online na biblioteca", counts.onlineSeries],
          ["Coleções", counts.collections],
          ["Extensões", counts.extensions],
        ].map(([label, n]) => (
          <div key={label} className="rounded-md border border-border bg-surface px-3 py-2">
            <dt className="text-xs text-muted">{label}</dt>
            <dd className="font-mono text-base">{(n as number).toLocaleString("pt-BR")}</dd>
          </div>
        ))}
      </dl>
      {preview.older && <p className="text-muted">Feito numa versão anterior do Prancha. Os dados são atualizados ao abrir.</p>}
      {preview.repositories.length > 0 && <p className="text-muted">{plural(preview.repositories.length, "repositório de extensões", "repositórios de extensões")}.</p>}
      {preview.missingExtensions.length > 0 && (
        <div>
          <p className="font-medium">Extensões para instalar de novo pelo repositório</p>
          <ul className="mt-1 list-disc pl-5 text-muted">
            {preview.missingExtensions.map((e) => (
              <li key={e.id}>
                {e.name} {e.version} ({e.repository})
              </li>
            ))}
          </ul>
        </div>
      )}
      <div className="flex gap-2 rounded-md border border-attention/40 bg-attention-subtle px-3 py-2">
        <TriangleAlert size={16} className="mt-0.5 shrink-0 text-attention" aria-hidden />
        <p>
          Os dados atuais do Prancha serão substituídos por este backup, e o app reinicia. Uma cópia deles fica em Cópias automáticas. Arquivos de HQ e capítulos
          baixados não mudam.
        </p>
      </div>
    </div>
  );
}

/** O diálogo de restauração, um só para o app inteiro. Validar não muda nada; só "Substituir e reiniciar" muda. */
export function BackupRestoreHost() {
  const source = useSyncExternalStore(subscribe, () => request);
  const [state, setState] = useState<{ for: BackupSource; preview?: BackupPreview; error?: string } | null>(null);
  const [restarting, setRestarting] = useState(false);
  const toast = useToast();
  useEffect(() => {
    if (!source) return;
    let live = true;
    void api
      .backupInspect(source)
      .then((preview) => live && setState({ for: source, preview }))
      .catch((e) => live && setState({ for: source, error: errorMessage(e) }));
    return () => {
      live = false;
    };
  }, [source]);
  if (!source) return null;
  const current = state?.for === source ? state : null;
  const close = () => {
    if (restarting) return;
    setState(null);
    closeRestore();
  };
  const restore = async () => {
    setRestarting(true);
    try {
      await api.backupRestore(source);
    } catch (e) {
      setRestarting(false);
      toast.error("Não foi possível restaurar", errorMessage(e));
    }
  };
  return (
    <Dialog
      open
      title={current?.error ? "Este backup não pode ser restaurado" : "Restaurar backup?"}
      icon={<ArchiveRestore size={20} className="mt-0.5 text-muted" aria-hidden />}
      onClose={close}
      dismissible={!restarting}
      footer={
        current?.preview ? (
          <>
            <Button onClick={close} disabled={restarting}>
              Cancelar
            </Button>
            <Button variant="danger" icon={RotateCcw} loading={restarting} onClick={() => void restore()}>
              Substituir e reiniciar
            </Button>
          </>
        ) : (
          <Button onClick={close}>Fechar</Button>
        )
      }
    >
      {restarting ? (
        <Spinner label="Reiniciando o Prancha…" />
      ) : current?.preview ? (
        <PreviewBody preview={current.preview} />
      ) : current?.error ? (
        <ErrorState title="Nada foi alterado" message={current.error} />
      ) : (
        <Spinner label="Conferindo o backup…" />
      )}
    </Dialog>
  );
}

/** Depois de reiniciar por uma restauração: avisa uma vez se deu certo ou não. */
export function BackupNotice() {
  const toast = useToast();
  const latest = useRef(toast);
  useEffect(() => {
    latest.current = toast;
  });
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    void api
      .backupStatus()
      .then((outcome) => {
        if (!outcome) return;
        if (outcome.ok) latest.current.success("Backup restaurado", "HQs cujo arquivo está em outro lugar aparecem como ausentes e podem ser localizadas de novo. As capas estão sendo recriadas.");
        else latest.current.error("A restauração não foi aplicada", `Os dados continuam como estavam. ${outcome.message ?? ""}`.trim());
      })
      .catch(() => undefined);
  }, []);
  return null;
}

/** Grupo "Cópias de segurança" em Configurações › Armazenamento. */
export function BackupGroup({ anchor }: { anchor: (id: string, children: ReactNode) => ReactNode }) {
  const toast = useToast();
  const info = useHint("Cópias de segurança", true);
  const [copies, setCopies] = useState<BackupCopy[] | null>(null);
  const [exporting, setExporting] = useState(false);
  const refresh = () => void api.backupList().then(setCopies).catch(() => setCopies([]));
  useEffect(refresh, []);
  const exportBackup = async () => {
    setExporting(true);
    try {
      const path = await api.backupExport();
      if (path) toast.success("Backup exportado", path);
    } catch (e) {
      toast.error("Não foi possível exportar o backup", errorMessage(e));
    } finally {
      setExporting(false);
    }
  };
  const pick = async () => {
    try {
      const path = await api.backupPick();
      if (path) openRestore({ kind: "file", path });
    } catch (e) {
      toast.error("Não foi possível abrir o arquivo", errorMessage(e));
    }
  };
  return (
    <div role="group" aria-labelledby="settings-backup-title" className="space-y-3 border-t border-border pt-3">
      <div>
        <h3 id="settings-backup-title" className="font-semibold">
          Cópias de segurança
          {info.toggle}
        </h3>
        <HintText hint={info} className="text-sm text-muted">
          Biblioteca, progresso, estados de leitura, coleções, Leitura Guiada, obras online, repositórios e extensões. Arquivos de HQ e capítulos baixados não entram no
          backup: guarde essas pastas à parte.
        </HintText>
      </div>
      {anchor(
        "backup-exportar",
        <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-2">
          <div className="min-w-56 flex-1">
            <TitledHint title="Backup em arquivo">Um arquivo .prancha-backup para guardar ou levar a outro computador. A conta do MyAnimeList e a telemetria não vão junto.</TitledHint>
          </div>
          <div className="flex shrink-0 flex-wrap gap-2">
            <Button phoneIconOnly icon={DatabaseBackup} loading={exporting} onClick={() => void exportBackup()}>
              Exportar backup…
            </Button>
            <Button phoneIconOnly icon={FolderOpen} onClick={() => void pick()}>
              Restaurar de arquivo…
            </Button>
          </div>
        </div>,
      )}
      {anchor(
        "backup-automaticas",
        <div>
          <TitledHint title="Cópias automáticas">Uma por dia e uma antes de cada atualização do banco ou restauração, guardadas na pasta de dados.</TitledHint>
          {copies === null ? (
            <Spinner label="Carregando…" className="mt-2" />
          ) : copies.length === 0 ? (
            <p className="mt-2 text-sm text-muted">Nenhuma cópia ainda. A primeira é feita alguns segundos depois de abrir o app.</p>
          ) : (
            <ul aria-label="Cópias automáticas" className="mt-2 divide-y divide-border rounded-md border border-border">
              {copies.map((c) => (
                <li key={c.name} className="flex items-center justify-between gap-3 px-3 py-2">
                  <div className="min-w-0">
                    <p className="text-sm font-medium">{KIND_LABELS[c.kind]}</p>
                    <p className="text-xs text-muted">
                      {formatDate(c.createdAt)} · {formatBytes(c.bytes)}
                    </p>
                  </div>
                  <Button phoneIconOnly size="sm" icon={ArchiveRestore} aria-label={`Restaurar cópia ${KIND_LABELS[c.kind].toLowerCase()} de ${formatDate(c.createdAt)}`} onClick={() => openRestore({ kind: "auto", name: c.name })}>
                    Restaurar
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </div>,
      )}
    </div>
  );
}
