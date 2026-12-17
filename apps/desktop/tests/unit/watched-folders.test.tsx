// Pastas monitoradas na interface (M06): adicionar, estados de cada pasta e parar de monitorar.
// O backend (folders.rs) tem os próprios testes; aqui ele é simulado por mockIPC.
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { App } from "../../src/app/App";
import type { LibraryFolder } from "@prancha/shared/domain/types";
import { folderSummary } from "../../src/features/settings/WatchedFolders";

type Call = { cmd: string; args: Record<string, unknown> };
let calls: Call[];
let folders: LibraryFolder[];
let picked: string[] | null;
let addError: { code: string; message: string } | null;

const folder = (over: Partial<LibraryFolder> = {}): LibraryFolder => ({
  id: 1,
  path: "D:\\Quadrinhos",
  name: "Quadrinhos",
  available: true,
  scanning: false,
  comics: 12,
  missing: 0,
  cloudOnly: 0,
  problems: [],
  problemCount: 0,
  lastScanAt: null,
  ...over,
});

beforeEach(() => {
  calls = [];
  folders = [];
  picked = ["E:\\Mangás"];
  addError = null;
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
        case "pick_import_paths":
          return picked;
        case "library_folders_list":
          return folders;
        case "library_folder_add":
          if (addError) throw addError;
          folders = [...folders, folder({ id: 9, path: args.path as string, name: "Mangás", comics: 0, scanning: true })];
          return folders;
        case "library_folder_remove":
          folders = folders.filter((f) => f.id !== args.id);
          return folders;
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

async function openLibrarySettings() {
  const user = userEvent.setup();
  render(<App />);
  await user.click(await screen.findByRole("button", { name: "Configurações" }));
  const nav = await screen.findByRole("navigation", { name: "Categorias das configurações" });
  await user.click(within(nav).getByRole("button", { name: "Biblioteca" }));
  return { user, group: await screen.findByRole("group", { name: "Pastas monitoradas" }) };
}

const sent = (cmd: string) => calls.filter((c) => c.cmd === cmd);

describe("Pastas monitoradas", () => {
  it("sem pastas, explica e adiciona a escolhida no seletor", async () => {
    const { user, group } = await openLibrarySettings();
    expect(await within(group).findByText(/Nenhuma pasta monitorada/)).toBeInTheDocument();
    await user.click(within(group).getByRole("button", { name: "Adicionar pasta…" }));
    expect(await screen.findByText("Pasta monitorada")).toBeInTheDocument();
    expect(sent("pick_import_paths")[0]!.args.mode).toBe("folder");
    expect(sent("library_folder_add")[0]!.args.path).toBe("E:\\Mangás");
    const list = within(group).getByRole("list", { name: "Pastas monitoradas" });
    expect(within(list).getByText("E:\\Mangás")).toBeInTheDocument();
    expect(within(list).getByText("Procurando arquivos novos…")).toBeInTheDocument();
  });

  it("cancelar o seletor não adiciona nada e um erro do backend aparece", async () => {
    picked = null;
    const { user, group } = await openLibrarySettings();
    await user.click(await within(group).findByRole("button", { name: "Adicionar pasta…" }));
    await waitFor(() => expect(sent("pick_import_paths")).toHaveLength(1));
    expect(sent("library_folder_add")).toHaveLength(0);

    picked = ["D:\\Quadrinhos\\Marvel"];
    addError = { code: "exists", message: "Essa pasta fica dentro de “D:\\Quadrinhos”, que já é monitorada." };
    await user.click(within(group).getByRole("button", { name: "Adicionar pasta…" }));
    expect(await screen.findByText("Não foi possível monitorar a pasta")).toBeInTheDocument();
    expect(screen.getByText(/já é monitorada/)).toBeInTheDocument();
  });

  it("mostra pasta indisponível, arquivos na nuvem e arquivos que não abriram", async () => {
    folders = [
      folder({ id: 1, available: false }),
      folder({ id: 2, path: "C:\\OneDrive\\HQs", name: "HQs", cloudOnly: 3, problemCount: 1, problems: [{ name: "quebrado.cbz", message: "O arquivo está corrompido." }] }),
    ];
    const { user, group } = await openLibrarySettings();
    const list = await within(group).findByRole("list", { name: "Pastas monitoradas" });
    expect(within(list).getByText(/Indisponível agora\. As HQs dela não são marcadas como ausentes/)).toBeInTheDocument();
    expect(within(list).getByRole("button", { name: "Procurar agora em Quadrinhos" })).toBeDisabled();
    expect(within(list).getByText(/3 arquivos estão só na nuvem e não foram adicionados/)).toBeInTheDocument();
    await user.click(within(list).getByText("1 arquivo não pôde ser adicionado"));
    expect(within(list).getByText("quebrado.cbz")).toBeVisible();

    await user.click(within(list).getByRole("button", { name: "Procurar agora em HQs" }));
    await waitFor(() => expect(sent("library_folder_rescan")[0]!.args.id).toBe(2));
  });

  it("parar de monitorar pede confirmação e diz que as HQs ficam", async () => {
    folders = [folder()];
    const { user, group } = await openLibrarySettings();
    await user.click(await within(group).findByRole("button", { name: "Parar de monitorar Quadrinhos" }));
    const dialog = await screen.findByRole("dialog", { name: "Parar de monitorar “Quadrinhos”?" });
    expect(within(dialog).getByText(/continuam na biblioteca, com o progresso/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Parar de monitorar" }));
    await waitFor(() => expect(sent("library_folder_remove")[0]!.args.id).toBe(1));
    expect(await within(group).findByText(/Nenhuma pasta monitorada/)).toBeInTheDocument();
  });

  it("o resumo conta HQs, ausentes e a última procura", () => {
    expect(folderSummary(folder({ comics: 1 }))).toBe("1 HQ");
    const text = folderSummary(folder({ comics: 12, missing: 2, lastScanAt: Date.UTC(2026, 11, 16, 12) }));
    expect(text).toMatch(/^12 HQs · 2 ausentes · procurada em /);
  });
});
