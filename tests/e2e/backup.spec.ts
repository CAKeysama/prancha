// Backup no executável real: exportar numa instalação, restaurar noutra (pasta de dados vazia) e conferir
// que a HQ, o progresso e a coleção voltam. A restauração é aplicada na abertura seguinte.
import { existsSync, rmSync } from "node:fs";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { FIXTURES, copyDir, freshDataDir, launchApp, shot } from "./harness";

function invoke<T>(page: Page, cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return page.evaluate(
    ([c, a]) => (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke(c as string, a),
    [cmd, args] as const,
  ) as Promise<T>;
}

async function openStorage(page: Page) {
  await page.getByRole("button", { name: "Configurações" }).click();
  await page.getByRole("navigation", { name: "Categorias das configurações" }).getByRole("button", { name: "Armazenamento" }).click();
  return page.getByRole("group", { name: "Cópias de segurança" });
}

test("exportar numa instalação e restaurar noutra traz a HQ, o progresso e a coleção", async () => {
  const origin = freshDataDir("backup-origem");
  const files = join(origin, "..", "backup-arquivos");
  rmSync(files, { recursive: true, force: true });
  copyDir(FIXTURES, files);
  const backupFile = join(files, "teste.prancha-backup");

  let app = await launchApp(origin);
  try {
    const page = app.page;
    await page.getByRole("button", { name: "Pular configuração" }).click();
    app.nextPick([join(files, "biblioteca", "O Farol de Papel 01.cbz")]);
    await page.getByRole("button", { name: "Adicionar quadrinhos" }).first().click();
    await expect(page.getByRole("region", { name: "Importação de quadrinhos" }).getByText("Importação concluída", { exact: true })).toBeVisible({ timeout: 60_000 });
    const comics = await invoke<Array<{ id: number; title: string }>>(page, "list_comics", { query: {} });
    const id = comics.find((c) => c.title.startsWith("O Farol de Papel"))!.id;
    await invoke(page, "save_progress", { id, pageIndex: 2, pageCount: 4, scrollRatio: 0 });
    const collection = await invoke<number>(page, "create_collection", { name: "Para reler" });
    await invoke(page, "add_to_collection", { collectionId: collection, comicIds: [id] });

    const group = await openStorage(page);
    app.nextPick([backupFile]);
    await group.getByRole("button", { name: "Exportar backup…" }).click();
    await expect(page.getByText("Backup exportado")).toBeVisible();
    expect(existsSync(backupFile)).toBe(true);
    await shot(page, "backup-configuracoes");
  } finally {
    await app.close();
  }

  const target = freshDataDir("backup-destino");
  app = await launchApp(target);
  try {
    const page = app.page;
    await page.getByRole("button", { name: "Pular configuração" }).click();
    const group = await openStorage(page);
    app.nextPick([backupFile]);
    await group.getByRole("button", { name: "Restaurar de arquivo…" }).click();
    const dialog = page.getByRole("dialog", { name: "Restaurar backup?" });
    await expect(dialog).toBeVisible();
    await shot(page, "backup-previa");
    const exited = new Promise<void>((resolve) => app.proc.once("exit", () => resolve()));
    await dialog.getByRole("button", { name: "Substituir e reiniciar" }).click();
    await exited;
  } finally {
    await app.close(false);
  }

  app = await launchApp(target);
  try {
    const page = app.page;
    await expect(page.getByText("Backup restaurado")).toBeVisible();
    const comics = await invoke<Array<{ title: string; progress: { pageIndex: number } | null }>>(page, "list_comics", { query: {} });
    const comic = comics.find((c) => c.title.startsWith("O Farol de Papel"));
    expect(comic?.progress?.pageIndex).toBe(2);
    const collections = await invoke<Array<{ name: string }>>(page, "list_collections");
    expect(collections.map((c) => c.name)).toContain("Para reler");
    // Os dados de antes (a instalação vazia) ficaram numa cópia automática.
    const copies = await invoke<Array<{ kind: string }>>(page, "backup_list");
    expect(copies.some((c) => c.kind === "restore")).toBe(true);
  } finally {
    await app.close();
  }
});
