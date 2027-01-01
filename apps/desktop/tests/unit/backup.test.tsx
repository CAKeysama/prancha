// Cópias de segurança na interface: exportar, prévia da restauração, confirmação e aviso depois de reiniciar.
// O backend (backup.rs) tem os próprios testes; aqui ele é simulado por mockIPC.
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { App } from "../../src/app/App";
import type { BackupCopy, BackupPreview, RestoreOutcome } from "@prancha/shared/domain/types";
import { isBackupFile } from "../../src/features/backup/Backup";

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let copies: BackupCopy[];
let preview: BackupPreview | { error: string };
let outcome: RestoreOutcome | null;
let exported: string | null;
let picked: string | null;

const PREVIEW: BackupPreview = {
  kind: "file",
  createdAt: Date.UTC(2026, 11, 1, 15),
  appVersion: "0.14.0",
  schema: 11,
  older: false,
  counts: { comics: 42, onlineSeries: 7, collections: 3, extensions: 2 },
  repositories: [{ name: "Repo", url: "https://exemplo.org/r.json", keyFingerprint: "fp" }],
  missingExtensions: [{ id: "ext", name: "Fonte Exemplo", version: "1.2.0", repository: "Repo" }],
};

let online = 0;

beforeEach(() => {
  calls = [];
  online = 3 * 1024 * 1024;
  copies = [{ name: "diaria-20261201-100000.db", kind: "daily", createdAt: Date.UTC(2026, 11, 1, 13), bytes: 2_500_000 }];
  preview = PREVIEW;
  outcome = null;
  exported = "C:/Users/x/Prancha-2026-12-15.prancha-backup";
  picked = "C:/Users/x/antigo.prancha-backup";
  mockWindows("main");
  mockIPC(
    (cmd, payload) => {
      const args = (payload ?? {}) as Record<string, unknown>;
      calls.push({ cmd, args });
      switch (cmd) {
        case "get_settings":
          return { onboarding: { status: "completed", step: 4, comicId: null } };
        case "get_home":
          return { total: 0, continueReading: [], recentlyAdded: [], favorites: [], recentlyOpened: [] };
        case "list_comics":
        case "list_collections":
        case "pending_pdf_covers":
          return [];
        case "storage_info":
          return { dataDir: "C:/dados", databaseBytes: 1024, coversBytes: 2048, pagesBytes: 0, onlineBytes: online };
        case "clear_online_cache": {
          const freed = online;
          online = 0;
          return freed;
        }
        case "backup_list":
          return copies;
        case "backup_export":
          return exported;
        case "backup_pick":
          return picked;
        case "backup_inspect":
          if ("error" in preview) throw { code: "backup_newer", message: preview.error };
          return { ...preview, kind: (args.source as { kind: string }).kind };
        case "backup_restore":
          return null;
        case "backup_status":
          return outcome;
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
});

async function openStorage() {
  const user = userEvent.setup();
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Configurações" }));
  const nav = await screen.findByRole("navigation", { name: "Categorias das configurações" });
  await user.click(within(nav).getByRole("button", { name: "Armazenamento" }));
  return { user, group: await screen.findByRole("group", { name: "Cópias de segurança" }) };
}

const restored = () => calls.filter((c) => c.cmd === "backup_restore");

describe("Cópias de segurança", () => {
  it("lista as cópias automáticas e exporta avisando onde ficou", async () => {
    const { user, group } = await openStorage();
    const list = await within(group).findByRole("list", { name: "Cópias automáticas" });
    expect(within(list).getByText("Diária")).toBeInTheDocument();
    expect(within(list).getByText(/2,4 MB/)).toBeInTheDocument();

    await user.click(within(group).getByRole("button", { name: "Exportar backup…" }));
    expect(await screen.findByText("Backup exportado")).toBeInTheDocument();
    expect(screen.getByText(exported!)).toBeInTheDocument();
  });

  it("apaga o histórico de leitura só depois de confirmar", async () => {
    const { user } = await openStorage();
    const cleared = () => calls.filter((c) => c.cmd === "reading_log_clear").length;
    await user.click(screen.getByRole("button", { name: "Apagar histórico" }));
    const dialog = await screen.findByRole("dialog", { name: "Apagar o histórico de leitura?" });
    expect(cleared()).toBe(0);
    await user.click(within(dialog).getByRole("button", { name: "Apagar histórico" }));
    expect(await screen.findByText("Histórico de leitura apagado")).toBeInTheDocument();
    expect(cleared()).toBe(1);
  });

  it("cancelar o diálogo de salvar não mostra nada", async () => {
    exported = null;
    const { user, group } = await openStorage();
    await user.click(within(group).getByRole("button", { name: "Exportar backup…" }));
    await waitFor(() => expect(calls.some((c) => c.cmd === "backup_export")).toBe(true));
    expect(screen.queryByText("Backup exportado")).not.toBeInTheDocument();
  });

  it("a prévia mostra o que vem no backup e nada muda sem confirmar", async () => {
    const { user, group } = await openStorage();
    await user.click(within(group).getByRole("button", { name: "Restaurar de arquivo…" }));
    const dialog = await screen.findByRole("dialog", { name: "Restaurar backup?" });
    expect(await within(dialog).findByText("42")).toBeInTheDocument();
    expect(within(dialog).getByText(/Prancha 0\.14\.0/)).toBeInTheDocument();
    expect(within(dialog).getByText(/Fonte Exemplo 1\.2\.0/)).toBeInTheDocument();
    expect(calls.find((c) => c.cmd === "backup_inspect")?.args.source).toEqual({ kind: "file", path: picked });

    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(restored()).toHaveLength(0);
  });

  it("confirmar restaura a cópia automática escolhida e mostra que vai reiniciar", async () => {
    const { user, group } = await openStorage();
    const list = await within(group).findByRole("list", { name: "Cópias automáticas" });
    await user.click(within(list).getByRole("button", { name: /Restaurar cópia diária/ }));
    const dialog = await screen.findByRole("dialog", { name: "Restaurar backup?" });
    await user.click(await within(dialog).findByRole("button", { name: "Substituir e reiniciar" }));
    await waitFor(() => expect(restored()).toHaveLength(1));
    expect(restored()[0]!.args.source).toEqual({ kind: "auto", name: "diaria-20261201-100000.db" });
    expect(within(dialog).getByText("Reiniciando o Prancha…")).toBeInTheDocument();
  });

  it("backup recusado mostra o motivo e não oferece restaurar", async () => {
    preview = { error: "Este backup é de uma versão mais nova do Prancha. Atualize o aplicativo para restaurá-lo." };
    const { user, group } = await openStorage();
    await user.click(within(group).getByRole("button", { name: "Restaurar de arquivo…" }));
    const dialog = await screen.findByRole("dialog", { name: "Este backup não pode ser restaurado" });
    expect(within(dialog).getByText(/versão mais nova/)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Substituir e reiniciar" })).not.toBeInTheDocument();
  });

  it("depois de reiniciar, avisa que o backup foi restaurado", async () => {
    outcome = { ok: true, message: null };
    render(<App />);
    expect(await screen.findByText("Backup restaurado")).toBeInTheDocument();
  });

  it("se a troca falhou, avisa que os dados continuam como estavam", async () => {
    outcome = { ok: false, message: "Não há espaço livre suficiente." };
    render(<App />);
    expect(await screen.findByText("A restauração não foi aplicada")).toBeInTheDocument();
    expect(screen.getByText(/Os dados continuam como estavam\. Não há espaço livre suficiente\./)).toBeInTheDocument();
  });

  it("reconhece o arquivo de backup pela extensão", () => {
    expect(isBackupFile("C:/x/Prancha-2026-12-15.PRANCHA-BACKUP")).toBe(true);
    expect(isBackupFile("C:/x/revista.cbz")).toBe(false);
  });
});

describe("Páginas lidas online", () => {
  it("mostram quanto ocupam e limpam depois de confirmar", async () => {
    const { user } = await openStorage();
    const usage = await screen.findByText("Páginas lidas online");
    expect(usage.parentElement).toHaveTextContent("3 MB");
    await user.click(screen.getByRole("button", { name: "Limpar páginas online" }));
    const dialog = await screen.findByRole("dialog", { name: "Limpar as páginas lidas online?" });
    expect(calls.some((c) => c.cmd === "clear_online_cache")).toBe(false);
    await user.click(within(dialog).getByRole("button", { name: "Limpar páginas" }));
    expect(await screen.findByText("Páginas online removidas")).toBeInTheDocument();
    expect(calls.filter((c) => c.cmd === "clear_online_cache")).toHaveLength(1);
  });
});
