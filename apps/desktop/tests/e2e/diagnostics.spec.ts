// Registro de diagnóstico no executável real: arquivo de registro, aviso de sessão interrompida,
// relatório sem dados pessoais e telas de falha. As falhas de tela e do leitor são provocadas por
// PRANCHA_E2E_FAULT, que só existe em builds de depuração.
import { existsSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { FIXTURES, copyDir, freshDataDir, launchApp, shot, type AppSession } from "./harness";

const CRASH = "O Prancha fechou de forma inesperada da última vez.";

function invoke<T>(page: Page, cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  return page.evaluate(
    ([c, a]) => (window as unknown as { __TAURI_INTERNALS__: { invoke: (cmd: string, args: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__.invoke(c as string, a),
    [cmd, args] as const,
  ) as Promise<T>;
}

function readLog(dataDir: string): string {
  const dir = join(dataDir, "logs");
  return readdirSync(dir)
    .filter((f) => f.endsWith(".log"))
    .map((f) => readFileSync(join(dir, f), "utf8"))
    .join("\n");
}

async function launch(dir: string, fault?: "screen" | "reader"): Promise<AppSession> {
  if (fault) process.env.PRANCHA_E2E_FAULT = fault;
  try {
    return await launchApp(dir);
  } finally {
    delete process.env.PRANCHA_E2E_FAULT;
  }
}

test.describe.serial("registro e relatório", () => {
  const dir = freshDataDir("diagnostico");
  let app: AppSession;

  test.afterAll(async () => app?.close());

  test("o registro é criado na pasta de dados", async () => {
    app = await launch(dir);
    await app.page.getByRole("button", { name: "Pular configuração" }).click();
    await expect.poll(() => existsSync(join(dir, "logs", "prancha.log"))).toBe(true);
    await expect.poll(() => readLog(dir)).toContain("iniciando");
  });

  test("depois de uma saída inesperada, o aviso aparece uma vez", async () => {
    await app.close(false);
    app = await launch(dir);
    await expect(app.page.getByText(CRASH)).toBeVisible();
    await shot(app.page, "diagnostico-sessao-interrompida");
    await app.close();
    app = await launch(dir);
    await expect(app.page.getByRole("navigation", { name: "Navegação principal" })).toBeVisible();
    await app.page.waitForTimeout(1500);
    await expect(app.page.getByText(CRASH)).toHaveCount(0);
    expect(readLog(dir)).toContain("fechado normalmente");
  });

  test("o relatório tem o cabeçalho e nenhum caminho da pessoa", async () => {
    const page = app.page;
    await page.getByRole("button", { name: "Configurações" }).click();
    await page.getByRole("navigation", { name: "Categorias das configurações" }).getByRole("button", { name: "Geral" }).click();
    const group = page.getByRole("group", { name: "Diagnóstico" });
    await expect(group).toBeVisible();
    await shot(page, "diagnostico-configuracoes");
    await group.getByRole("button", { name: "Copiar relatório" }).click();
    await expect(page.getByText("Relatório copiado. Nada foi enviado.").or(page.getByRole("dialog", { name: "Relatório de diagnóstico" }))).toBeVisible();

    const report = await invoke<string>(page, "diagnostics_report");
    expect(report).toContain("Relatório de diagnóstico do Prancha");
    expect(report).not.toContain(dir);
    expect(report).not.toContain(dir.replaceAll("\\", "/"));
    const home = process.env.USERPROFILE;
    if (home) expect(report.toLowerCase()).not.toContain(home.toLowerCase());
  });
});

test("falha de tela: a barra lateral continua e Tentar de novo volta a desenhar", async () => {
  const dir = freshDataDir("diagnostico-tela");
  const app = await launch(dir, "screen");
  try {
    const page = app.page;
    await page.getByRole("button", { name: "Pular configuração" }).click().catch(() => undefined);
    await expect(page.getByText("Esta tela teve um problema")).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Navegação principal" })).toBeVisible();
    await shot(page, "diagnostico-falha-de-tela");
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByText("Esta tela teve um problema")).toHaveCount(0);
    await expect.poll(() => readLog(dir)).toContain("falha de teste (screen)");
  } finally {
    await app.close();
  }
});

test("falha do leitor: tela própria e Voltar sai do leitor", async () => {
  const dir = freshDataDir("diagnostico-leitor");
  const files = join(dir, "..", "diagnostico-leitor-arquivos");
  rmSync(files, { recursive: true, force: true });
  copyDir(FIXTURES, files);
  const app = await launch(dir, "reader");
  try {
    const page = app.page;
    await page.getByRole("button", { name: "Pular configuração" }).click();
    app.nextPick([join(files, "biblioteca", "O Farol de Papel 01.cbz")]);
    await page.getByRole("button", { name: "Adicionar quadrinhos" }).first().click();
    const panel = page.getByRole("region", { name: "Importação de quadrinhos" });
    await expect(panel.getByText("Importação concluída", { exact: true })).toBeVisible({ timeout: 60_000 });
    await page.getByRole("navigation", { name: "Navegação principal" }).getByRole("button", { name: "Minha biblioteca" }).click();
    await page.getByRole("button", { name: "Ver detalhes de O Farol de Papel" }).click();
    await page.getByRole("button", { name: /^(Ler|Continuar leitura|Ler novamente)$/ }).click();
    await expect(page.getByText("Não foi possível continuar a leitura")).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Navegação principal" })).toHaveCount(0);
    await shot(page, "diagnostico-falha-do-leitor");
    await page.getByRole("button", { name: "Voltar" }).click();
    await expect(page.getByRole("navigation", { name: "Navegação principal" })).toBeVisible();
    await expect.poll(() => readLog(dir)).toContain("falha de teste (reader)");
  } finally {
    await app.close();
  }
});
