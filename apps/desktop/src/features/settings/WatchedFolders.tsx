// Pastas monitoradas (M06): arquivos novos nelas entram sozinhos na biblioteca.
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { CloudOff, FolderMinus, FolderPlus, RefreshCw, TriangleAlert } from "lucide-react";
import { Button } from "../../components/Button";
import { ConfirmDialog } from "../../components/Dialog";
import { Spinner } from "../../components/Feedback";
import { useToast } from "../../components/Toast";
import { formatDate } from "@prancha/shared/domain/progress";
import type { LibraryFolder } from "@prancha/shared/domain/types";
import { api, errorMessage } from "@prancha/shared/services/api";
import { onLibraryChanged, onLibraryFolders } from "@prancha/shared/services/events";

const plural = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;

export function folderSummary(folder: LibraryFolder): string {
  const parts = [plural(folder.comics, "HQ", "HQs")];
  if (folder.missing > 0) parts.push(plural(folder.missing, "ausente", "ausentes"));
  if (folder.lastScanAt) parts.push(`procurada em ${formatDate(folder.lastScanAt)}`);
  return parts.join(" · ");
}

function FolderRow({ folder, onRemove }: { folder: LibraryFolder; onRemove: () => void }) {
  const toast = useToast();
  const rescan = () =>
    void api
      .libraryFolderRescan(folder.id)
      .then(() => toast.info("Procurando arquivos novos", folder.name))
      .catch((e) => toast.error("Não foi possível procurar", errorMessage(e)));
  return (
    <li className="space-y-1.5 px-3 py-2.5">
      <div className="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
        <div className="min-w-0 flex-1">
          <p className="font-medium">{folder.name}</p>
          <p className="font-mono text-xs break-all text-muted select-text">{folder.path}</p>
        </div>
        <div className="flex shrink-0 gap-2">
          <Button icon={RefreshCw} size="sm" disabled={!folder.available} onClick={rescan} aria-label={`Procurar agora em ${folder.name}`}>
            Procurar agora
          </Button>
          <Button icon={FolderMinus} size="sm" onClick={onRemove} aria-label={`Parar de monitorar ${folder.name}`}>
            Parar de monitorar
          </Button>
        </div>
      </div>
      {!folder.available ? (
        <p className="flex items-start gap-1.5 text-sm text-attention">
          <TriangleAlert size={15} className="mt-0.5 shrink-0" aria-hidden />
          Indisponível agora. As HQs dela não são marcadas como ausentes, e a pasta é procurada de novo quando voltar.
        </p>
      ) : folder.scanning ? (
        <Spinner label="Procurando arquivos novos…" className="text-sm text-muted" />
      ) : (
        <p className="text-sm text-muted">{folderSummary(folder)}</p>
      )}
      {folder.cloudOnly > 0 && (
        <p className="flex items-start gap-1.5 text-sm text-muted">
          <CloudOff size={15} className="mt-0.5 shrink-0" aria-hidden />
          {plural(folder.cloudOnly, "arquivo está só na nuvem e não foi adicionado", "arquivos estão só na nuvem e não foram adicionados")}. No OneDrive, escolha
          “Sempre manter neste dispositivo” para que entrem.
        </p>
      )}
      {folder.problemCount > 0 && (
        <details className="text-sm">
          <summary className="cursor-pointer text-muted">{plural(folder.problemCount, "arquivo não pôde ser adicionado", "arquivos não puderam ser adicionados")}</summary>
          <ul className="mt-1 space-y-1">
            {folder.problems.map((p) => (
              <li key={p.name}>
                <span className="font-medium">{p.name}</span>: <span className="text-muted">{p.message}</span>
              </li>
            ))}
          </ul>
          <p className="mt-1 text-xs text-muted">São lidos de novo quando o arquivo mudar.</p>
        </details>
      )}
    </li>
  );
}

export function WatchedFolders({ anchor }: { anchor: (id: string, children: ReactNode) => ReactNode }) {
  const toast = useToast();
  const [folders, setFolders] = useState<LibraryFolder[] | null>(null);
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<LibraryFolder | null>(null);
  const [busy, setBusy] = useState(false);
  const refresh = useCallback(() => void api.libraryFolders().then(setFolders).catch(() => setFolders([])), []);
  useEffect(() => {
    refresh();
    const offFolders = onLibraryFolders(refresh);
    const offLibrary = onLibraryChanged(refresh);
    return () => {
      offFolders();
      offLibrary();
    };
  }, [refresh]);

  const add = async () => {
    setAdding(true);
    try {
      const picked = await api.pickImportPaths("folder");
      const path = picked?.[0];
      if (!path) return;
      setFolders(await api.libraryFolderAdd(path));
      toast.success("Pasta monitorada", "Os arquivos dela estão sendo procurados. Os novos entram sozinhos daqui em diante.");
    } catch (e) {
      toast.error("Não foi possível monitorar a pasta", errorMessage(e));
    } finally {
      setAdding(false);
    }
  };
  const remove = async (folder: LibraryFolder) => {
    setBusy(true);
    try {
      setFolders(await api.libraryFolderRemove(folder.id));
      setRemoving(null);
    } catch (e) {
      toast.error("Não foi possível parar de monitorar", errorMessage(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div role="group" aria-labelledby="settings-folders-title" className="space-y-3 border-t border-border pt-3">
      {anchor(
        "pastas",
        <div className="space-y-2">
          <div className="flex flex-wrap items-start justify-between gap-x-6 gap-y-2">
            <div className="min-w-56 flex-1">
              <h3 id="settings-folders-title" className="font-semibold">
                Pastas monitoradas
              </h3>
              <p className="text-sm text-muted">
                Arquivos novos nessas pastas entram sozinhos na biblioteca quando terminam de ser copiados. HQs movidas ou renomeadas dentro delas mantêm o progresso.
              </p>
            </div>
            <Button icon={FolderPlus} loading={adding} onClick={() => void add()} className="shrink-0">
              Adicionar pasta…
            </Button>
          </div>
          {folders === null ? (
            <Spinner label="Carregando…" />
          ) : folders.length === 0 ? (
            <p className="text-sm text-muted">Nenhuma pasta monitorada. Sem elas, os arquivos só entram quando você importa.</p>
          ) : (
            <ul aria-label="Pastas monitoradas" className="divide-y divide-border rounded-md border border-border">
              {folders.map((f) => (
                <FolderRow key={f.id} folder={f} onRemove={() => setRemoving(f)} />
              ))}
            </ul>
          )}
        </div>,
      )}
      <ConfirmDialog
        open={removing !== null}
        title={removing ? `Parar de monitorar “${removing.name}”?` : ""}
        confirmLabel="Parar de monitorar"
        busy={busy}
        onCancel={() => setRemoving(null)}
        onConfirm={() => removing && void remove(removing)}
      >
        As HQs que vieram dela continuam na biblioteca, com o progresso. Arquivos novos nessa pasta deixam de entrar sozinhos.
      </ConfirmDialog>
    </div>
  );
}
