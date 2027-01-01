// O Recap no executável real: o histórico guardado vira as telas, com a política de segurança do app, e a imagem é
// salva e copiada.
import { existsSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { FIXTURES, copyDir, freshDataDir, launchApp, shot } from "./harness";

function invoke<T>(page: Page, cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return page.evaluate(
    ([c, a]) => (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke(c as string, a),
    [cmd, args] as const,
  ) as Promise<T>;
}

test("o Recap abre com o que foi lido, salva e copia a imagem", async () => {
  const data = freshDataDir("recap");
  const files = join(data, "..", "recap-arquivos");
  rmSync(files, { recursive: true, force: true });
  copyDir(FIXTURES, files);
  const image = join(files, "recap.png");
  const app = await launchApp(data);
  try {
    const { page } = app;
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    page.on("console", (message) => message.text().includes("Content Security Policy") && errors.push(message.text()));
    await page.getByRole("button", { name: "Pular configuração" }).click();
    await invoke(page, "start_import", { paths: [join(files, "biblioteca")] });
    const comics = () => invoke<Array<{ id: number; coverKind: string }>>(page, "list_comics", { query: {} });
    await expect.poll(async () => (await comics()).filter((comic) => comic.coverKind !== "pending").length, { timeout: 60_000 }).toBeGreaterThan(4);
    // Uma leitura por dia em dezembro do ano passado: em janeiro e fevereiro é ele que abre, e depois é o único ano com leituras.
    const year = new Date().getFullYear() - 1;
    for (const [i, { id }] of (await comics()).entries()) {
      const startedAt = new Date(year, 11, 5 + i, 21).getTime();
      const entry = { uid: `recap-${i}`, target: { kind: "comic", id }, startedAt, endedAt: startedAt + 900_000, activeMs: 900_000, pages: 10, pageCount: 10, finished: true, mode: "single", utcOffset: -new Date(startedAt).getTimezoneOffset() };
      await invoke(page, "reading_log_record", { entry });
    }

    await page.getByRole("button", { name: "Recap", exact: true }).click();
    await expect(page.getByText("Prancha Recap", { exact: true })).toBeVisible();
    await page.waitForTimeout(2500);
    await shot(page, "recap-capa");
    await page.keyboard.press("ArrowRight");
    await page.waitForTimeout(2500);
    await shot(page, "recap-tempo");
    await page.getByRole("navigation", { name: "Telas do Recap" }).getByRole("button").last().click();
    const save = page.getByRole("button", { name: "Salvar imagem" });
    await page.waitForTimeout(6000);
    await shot(page, "recap-imagem");
    app.nextPick([image]);
    await save.click();
    await expect(page.getByText("Imagem salva", { exact: true })).toBeVisible();
    expect(existsSync(image)).toBe(true);
    expect(readFileSync(image).subarray(1, 4).toString()).toBe("PNG");
    await page.waitForTimeout(500);
    await page.getByRole("button", { name: "Copiar imagem" }).click();
    await expect(page.getByText("Imagem copiada", { exact: true })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("button", { name: "Recap", exact: true })).toBeVisible();
    expect(errors).toEqual([]);
  } finally {
    await app.close();
  }
});
