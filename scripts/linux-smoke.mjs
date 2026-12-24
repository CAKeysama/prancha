// Abre o Prancha empacotado para Linux e usa o app de verdade: espera as boas-vindas, importa uma pasta de imagens e confere
// que a capa e a página chegam à tela. O build passa mesmo quando falta uma biblioteca no AppImage ou o WebKitGTK recusa o
// protocolo prancha://, e isso só aparece ao abrir.
// Uso: xvfb-run -a dbus-run-session node scripts/linux-smoke.mjs <executável> <pasta para a tela e o registro>
// Precisa do WebKitWebDriver (pacote webkit2gtk-driver).
import { spawn } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { ROOT } from "./changelog.mjs";

const wait = (ms) => new Promise((done) => setTimeout(done, ms));

function freePort() {
  return new Promise((done, fail) => {
    const server = createServer().once("error", fail);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => done(port));
    });
  });
}

/** Repete `probe` até ela devolver algo. As falhas do meio do caminho (a página ainda abrindo) não contam. */
export async function until(what, probe, timeoutMs = 60_000) {
  const deadline = Date.now() + timeoutMs;
  let last;
  while (Date.now() < deadline) {
    try {
      const value = await probe();
      if (value) return value;
    } catch (error) {
      last = error;
    }
    await wait(250);
  }
  throw new Error(`${what}: não aconteceu em ${timeoutMs / 1000} s.${last ? ` Último erro: ${last.message}` : ""}`);
}

/** Abre o app pelo WebDriver do WebKitGTK, com uma pasta de dados só dele. */
export async function openApp(exe, dataDir, env = {}) {
  const [port, native] = [await freePort(), await freePort()];
  const driver = spawn("WebKitWebDriver", [`--port=${port}`, `--host=127.0.0.1`], {
    env: { ...process.env, TAURI_WEBVIEW_AUTOMATION: "true", PRANCHA_DATA_DIR: dataDir, WEBKIT_INSPECTOR_SERVER_PORT: String(native), ...env },
    stdio: ["ignore", "inherit", "inherit"],
  });
  const request = async (method, path, body) => {
    const response = await fetch(`http://127.0.0.1:${port}${path}`, { method, body: body && JSON.stringify(body) });
    const { value } = await response.json();
    if (!response.ok) throw new Error(`${value.error}: ${value.message}`);
    return value;
  };
  await until("O WebKitWebDriver abrir", () => request("GET", "/status"));
  let session;
  try {
    const capabilities = { alwaysMatch: { "webkitgtk:browserOptions": { binary: resolve(exe), args: [] } } };
    session = `/session/${(await request("POST", "/session", { capabilities })).sessionId}`;
    await request("POST", `${session}/timeouts`, { script: 60_000 });
  } catch (error) {
    driver.kill();
    throw error;
  }
  const evaluate = (script, ...args) => request("POST", `${session}/execute/sync`, { script, args });
  return {
    evaluate,
    /** Um comando do backend, como a interface chama. */
    invoke: async (command, args = {}) => {
      const script = "const done = arguments[2]; window.__TAURI_INTERNALS__.invoke(arguments[0], arguments[1]).then((ok) => done({ ok }), (error) => done({ error }));";
      const { ok, error } = await request("POST", `${session}/execute/async`, { script, args: [command, args] });
      if (error) throw new Error(`${command}: ${JSON.stringify(error)}`);
      return ok;
    },
    text: () => evaluate("return document.body.innerText"),
    screenshot: async (file) => writeFileSync(file, Buffer.from(await request("GET", `${session}/screenshot`), "base64")),
    close: async () => {
      await request("DELETE", session).catch(() => undefined);
      driver.kill();
    },
  };
}

async function main([exe, out]) {
  if (!exe || !out) throw new Error("Uso: node scripts/linux-smoke.mjs <executável> <pasta de saída>");
  mkdirSync(out, { recursive: true });
  const work = mkdtempSync(join(tmpdir(), "prancha-"));
  const dataDir = join(work, "dados");
  const comic = join(work, "Quadrinho de teste");
  mkdirSync(comic);
  for (const page of ["001.png", "002.png"]) copyFileSync(join(ROOT, "apps", "desktop", "src-tauri", "icons", "icon.png"), join(comic, page));

  const app = await openApp(exe, dataDir);
  try {
    await until("As boas-vindas aparecerem", async () => (await app.text()).includes("Boas-vindas"));
    console.log("A tela de boas-vindas apareceu.");
    await app.invoke("start_import", { paths: [comic] });
    // O item entra no catálogo antes de a capa ficar pronta.
    const { id } = await until("A importação terminar", async () => (await app.invoke("list_comics", { query: {} })).find((c) => c.coverKind !== "pending"));
    // As mesmas duas formas da interface: numa imagem e por fetch, que passa pela política de segurança e pelo CORS.
    for (const path of [`cover/${id}`, `page/${id}/1`]) {
      const url = `prancha://localhost/${path}`;
      await app.evaluate("window.probe = {}; const img = new Image(); img.onload = () => (window.probe.width = img.naturalWidth); img.src = arguments[0]; fetch(arguments[0]).then((r) => (window.probe.status = r.status));", url);
      await until(`${url} chegar à tela`, async () => {
        const probe = await app.evaluate("return window.probe");
        return probe.width > 0 && probe.status === 200;
      });
      console.log(`${url} chegou à tela.`);
    }
  } finally {
    await app.screenshot(join(out, "tela.png")).catch((error) => console.error(`Sem captura da tela: ${error.message}`));
    await app.close();
    try {
      copyFileSync(join(dataDir, "logs", "prancha.log"), join(out, "prancha.log"));
    } catch {
      console.error("O app não deixou registro.");
    }
    rmSync(work, { recursive: true, force: true });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main(process.argv.slice(2)).catch((error) => {
    console.error(`::error::${error.message}`);
    process.exit(1);
  });
}
