import { describe, expect, it } from "vitest";
import { batchDoneLabel, rangeKeys, selectionOf, toggled, visibleOnly } from "../../src/domain/library-selection";
import type { LibraryItem } from "../../src/domain/library-items";

describe("seleção múltipla", () => {
  const visible = ["comic-1", "comic-3", "series-2", "comic-4"];

  it("Shift seleciona do item de referência ao clicado, nos dois sentidos, só entre os visíveis", () => {
    expect(rangeKeys(visible, "comic-1", "series-2")).toEqual(["comic-1", "comic-3", "series-2"]);
    expect(rangeKeys(visible, "comic-4", "comic-3")).toEqual(["comic-3", "series-2", "comic-4"]);
    // Referência escondida por um filtro: só o clicado.
    expect(rangeKeys(visible, "comic-2", "comic-4")).toEqual(["comic-4"]);
    expect(rangeKeys(visible, null, "comic-3")).toEqual(["comic-3"]);
    expect(rangeKeys(visible, "comic-1", "comic-9")).toEqual([]);
  });

  it("liga e desliga, e o que saiu da tela deixa a seleção", () => {
    expect([...toggled(new Set(["a"]), "b")]).toEqual(["a", "b"]);
    expect([...toggled(new Set(["a", "b"]), "a")]).toEqual(["b"]);
    expect([...visibleOnly(new Set(["comic-1", "comic-2"]), visible)]).toEqual(["comic-1"]);
  });

  it("separa HQs e obras para o backend", () => {
    const items = [{ id: 1 }, { id: 2, chapterCount: 3 }, { id: 3 }] as unknown as LibraryItem[];
    expect(selectionOf(items, new Set(["comic-1", "series-2"]))).toEqual({ comics: [1], series: [2] });
  });

  it("diz o que aconteceu", () => {
    expect(batchDoneLabel({ kind: "favorite", value: true }, { comics: 2, series: 1, downloads: 0 })).toBe("3 itens nos favoritos");
    expect(batchDoneLabel({ kind: "remove" }, { comics: 1, series: 0, downloads: 0 })).toBe("1 item removido da biblioteca");
    expect(batchDoneLabel({ kind: "read", value: true }, { comics: 2, series: 0, downloads: 0 })).toBe("2 itens marcados como concluídos");
    expect(batchDoneLabel({ kind: "download" }, { comics: 0, series: 2, downloads: 0 })).toBe("Nenhum capítulo novo para baixar");
  });
});
