// Barra das ações em lote (M26): aparece só com itens selecionados.

import { useEffect, useState } from "react";
import { CircleCheck, CircleDashed, Download, FolderPlus, MoreHorizontal, Star, StarOff, Trash2, X } from "lucide-react";
import { Button, IconButton } from "../../components/Button";
import { ConfirmDialog } from "../../components/Dialog";
import { Menu, type MenuEntry } from "../../components/Menu";
import { useToast } from "../../components/Toast";
import { useLibraryVersion } from "../../app/library-events";
import { DEVICE, useCompact } from "../../app/platform";
import { cn } from "../../components/cn";
import { batchDoneLabel, selectedLabel, type BatchAction, type BatchSelection } from "@prancha/shared/domain/library-selection";
import type { CollectionInfo } from "@prancha/shared/domain/types";
import { api, errorMessage } from "@prancha/shared/services/api";
import { sound } from "@prancha/shared/services/sound";

export function BatchBar({ selection, onClear }: { selection: BatchSelection; onClear: () => void }) {
  const toast = useToast();
  const { bump } = useLibraryVersion();
  const [busy, setBusy] = useState(false);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const [collections, setCollections] = useState<CollectionInfo[] | null>(null);
  const count = selection.comics.length + selection.series.length;
  // No celular, como a barra de ações da seleção do Mihon: ocupa a largura, só com ícones, e o nome sai ao tocar e segurar.
  const phone = useCompact();

  useEffect(() => {
    let alive = true;
    api
      .collections()
      .then((list) => alive && setCollections(list ?? []))
      .catch(() => alive && setCollections([]));
    return () => {
      alive = false;
    };
  }, []);

  const run = async (action: BatchAction) => {
    setBusy(true);
    try {
      const outcome = await api.libraryBatch(selection, action);
      if (action.kind === "favorite" && action.value) sound.play("confirm");
      if (action.kind === "remove") {
        sound.play("remove");
        onClear();
      }
      toast.success(batchDoneLabel(action, outcome));
      bump();
    } catch (e) {
      toast.error("Nada foi alterado", errorMessage(e));
    } finally {
      setBusy(false);
      setConfirmRemove(false);
    }
  };

  const collectionItems: MenuEntry[] =
    collections && collections.length > 0
      ? collections.map((c) => ({ label: c.name, onSelect: () => void run({ kind: "addToCollection", collectionId: c.id }) }))
      : [{ label: collections ? "Nenhuma coleção criada" : "Carregando…", onSelect: () => undefined, disabled: true }];
  const more: MenuEntry[] = [
    { label: "Remover dos favoritos", icon: StarOff, onSelect: () => void run({ kind: "favorite", value: false }) },
    { label: "Marcar como não lida", icon: CircleDashed, onSelect: () => void run({ kind: "read", value: false }) },
    { kind: "separator" },
    { label: "Remover da biblioteca…", icon: Trash2, danger: true, onSelect: () => setConfirmRemove(true) },
  ];

  return (
    <div className={cn("pointer-events-none sticky z-10 mt-4 flex justify-center", phone ? "bottom-2" : "bottom-4")}>
      <div
        role="toolbar"
        aria-label="Ações para os itens selecionados"
        data-batch-bar
        className={cn("pointer-events-auto flex items-center gap-1.5 rounded-lg border border-border bg-surface px-3 py-2 shadow-overlay", phone ? "w-full justify-between" : "flex-wrap")}
      >
        <span className="mr-1 text-sm font-semibold" aria-live="polite" data-testid="selection-count">
          {selectedLabel(count)}
        </span>
        {phone ? (
          <IconButton icon={Star} label="Favoritar" disabled={busy} onClick={() => void run({ kind: "favorite", value: true })} />
        ) : (
          <Button size="sm" icon={Star} disabled={busy} onClick={() => void run({ kind: "favorite", value: true })}>
            Favoritar
          </Button>
        )}
        {phone ? (
          <IconButton icon={CircleCheck} label="Marcar como concluída" disabled={busy} onClick={() => void run({ kind: "read", value: true })} />
        ) : (
          <Button size="sm" icon={CircleCheck} disabled={busy} onClick={() => void run({ kind: "read", value: true })}>
            Marcar como concluída
          </Button>
        )}
        <Menu
          label="Adicionar à coleção"
          align="start"
          items={collectionItems}
          trigger={(p) =>
            phone ? (
              <IconButton {...p} icon={FolderPlus} label="Adicionar à coleção" disabled={busy} />
            ) : (
              <Button {...p} size="sm" icon={FolderPlus} disabled={busy}>
                Adicionar à coleção
              </Button>
            )
          }
        />
        {selection.series.length > 0 &&
          (phone ? (
            <IconButton icon={Download} label="Baixar capítulos" disabled={busy} onClick={() => void run({ kind: "download" })} />
          ) : (
            <Button size="sm" icon={Download} disabled={busy} onClick={() => void run({ kind: "download" })}>
              Baixar capítulos
            </Button>
          ))}
        <Menu label="Mais ações em lote" items={more} trigger={(p) => <IconButton {...p} icon={MoreHorizontal} label="Mais ações em lote" size={phone ? undefined : "sm"} disabled={busy} />} />
        <IconButton icon={X} label="Limpar seleção" size={phone ? undefined : "sm"} variant="ghost" onClick={onClear} />
      </div>
      <ConfirmDialog
        open={confirmRemove}
        destructive
        title={`Remover ${count} ${count === 1 ? "item" : "itens"} da biblioteca?`}
        confirmLabel={`Remover ${count} ${count === 1 ? "item" : "itens"}`}
        busy={busy}
        onConfirm={() => void run({ kind: "remove" })}
        onCancel={() => setConfirmRemove(false)}
      >
        As HQs saem do catálogo com o progresso, os favoritos e as coleções; os arquivos continuam no {DEVICE}. As obras online saem da biblioteca com o progresso de leitura, e os capítulos baixados continuam como HQs.
      </ConfirmDialog>
    </div>
  );
}
