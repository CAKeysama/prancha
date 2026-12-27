// Recomendados do Início: a prateleira, o motivo, "Não me interessa" e "Ver tudo". O backend é simulado.
import { beforeEach, describe, expect, it } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { App } from "../../src/app/App";
import type { LibrarySeries, SeriesCard, Suggestion } from "@prancha/shared/domain/online";

const saved: LibrarySeries = { id: 100, title: "Farol", hasCover: false, sourceName: "Fonte", favorite: true, addedAt: 1, lastOpenedAt: null, following: false, newCount: 0, readStatus: "unread", chapterCount: 3, chaptersRead: 0, resume: null, collections: [] };

function card(id: number): SeriesCard {
  return { id, extensionId: "e", sourceId: "s", sourceName: "Fonte", remoteId: `r${id}`, title: `Sugerida ${id}`, hasCover: false, summary: null, author: null, genres: ["Ação"], status: null, language: "pt-BR", following: false, chapterSort: "desc", lastCheckedAt: null, lastUpdateAt: null, favorite: false, newCount: 0 };
}

let calls: Array<{ cmd: string; args: Record<string, unknown> }>;
let online: boolean;
let suggestions: () => Suggestion[];

beforeEach(() => {
  calls = [];
  online = true;
  suggestions = () => Array.from({ length: 15 }, (_, i) => ({ series: card(i + 1), because: "Farol" }));
  mockWindows("main");
  mockIPC(
    (cmd, payload) => {
      calls.push({ cmd, args: (payload ?? {}) as Record<string, unknown> });
      switch (cmd) {
        case "get_settings":
          return { "plugins.online": online, onboarding: { status: "completed", flow: 2, step: 0, readerTip: false } };
        case "get_home":
          return { total: 0, continueReading: [], recentlyAdded: [], favorites: [], recentlyOpened: [] };
        case "series_library":
          return [saved];
        case "series_suggestions":
          return suggestions();
        case "list_comics":
        case "list_collections":
        case "pending_pdf_covers":
          return [];
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
});

const shelf = () => screen.findByRole("region", { name: "Recomendados" });

describe("Recomendados no Início", () => {
  it("mostra 12 obras, e Ver tudo mostra o resto", async () => {
    render(<App />);
    const region = await shelf();
    expect(within(region).getAllByRole("listitem")).toHaveLength(12);
    await userEvent.click(within(region).getByRole("button", { name: "Ver tudo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Recomendados" })).toBeInTheDocument();
    expect(await screen.findByRole("heading", { level: 3, name: "Sugerida 15" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Início" })).toHaveAttribute("aria-current", "page");
  });

  it("tocar abre a obra", async () => {
    render(<App />);
    await userEvent.click(within(await shelf()).getByRole("button", { name: "Ver detalhes de Sugerida 1" }));
    await waitFor(() => expect(calls.find((c) => c.cmd === "series_stored")?.args.id).toBe(1));
  });

  it("o motivo só aparece nas ações, e Não me interessa pode ser desfeito", async () => {
    render(<App />);
    const region = await shelf();
    expect(screen.queryByText("Porque você lê Farol")).toBeNull();
    await userEvent.click(within(region).getByRole("button", { name: "Mais ações para Sugerida 2" }));
    expect(screen.getByText("Porque você lê Farol")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Não me interessa" }));
    const sent = () => calls.filter((c) => c.cmd === "series_suggestion_dismiss").map((c) => c.args);
    await waitFor(() => expect(sent()).toEqual([{ id: 2, dismissed: true }]));
    await userEvent.click(await screen.findByRole("button", { name: "Desfazer" }));
    await waitFor(() => expect(sent()).toEqual([{ id: 2, dismissed: true }, { id: 2, dismissed: false }]));
  });

  it("sem o que recomendar, ou se a conta falhar, a prateleira não aparece e o Início continua", async () => {
    suggestions = () => {
      throw new Error("falhou");
    };
    render(<App />);
    expect(await screen.findByRole("region", { name: "Favoritos" })).toBeInTheDocument();
    await waitFor(() => expect(calls.some((c) => c.cmd === "series_suggestions")).toBe(true));
    expect(screen.queryByRole("region", { name: "Recomendados" })).toBeNull();
  });

  it("com a leitura online desligada, nem pergunta", async () => {
    online = false;
    render(<App />);
    await screen.findByRole("heading", { level: 1, name: "Início" });
    expect(calls.some((c) => c.cmd === "series_suggestions")).toBe(false);
  });
});
