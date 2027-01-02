// TEMPORÁRIO: abre o Recap no executável de verdade, pelo protocolo de depuração do WebView2. Uso: node recap.mjs <exe> <fixtures> <pasta>
import { spawn } from "node:child_process";
import { cpSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [exe, fixtures, out] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const t0 = Date.now();
const log = (...a) => console.log(`[${((Date.now() - t0) / 1000).toFixed(1)} s]`, ...a);
setTimeout(() => (log("FALHOU: tempo esgotado"), process.exit(1)), 150_000).unref();
mkdirSync(join(out, "dados"), { recursive: true });
const pick = join(out, "pick.json");
if (exe !== "-") {
  cpSync(fixtures, join(out, "hqs"), { recursive: true });
  spawn(exe, [], { stdio: "ignore", env: { ...process.env, PRANCHA_DATA_DIR: join(out, "dados"), PRANCHA_E2E_PICK_FILE: pick, WEBVIEW2_USER_DATA_FOLDER: join(out, "webview") } });
}
let target;
for (let i = 0; i < 120 && !target; i++) {
  const list = await fetch("http://127.0.0.1:9333/json/list").then((r) => r.json()).catch(() => []);
  target = list.find((t) => t.type === "page" && /^https?:/.test(t.url));
  if (!target) await sleep(500);
}
if (!target) throw new Error("a página do app não apareceu");
log("página", target.url);
const ws = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((ok, no) => ((ws.onopen = ok), (ws.onerror = no)));
const waiting = new Map();
const errors = [];
let id = 0;
ws.onmessage = ({ data }) => {
  const m = JSON.parse(data);
  if (m.id) waiting.get(m.id)?.(m);
  else if (m.method === "Runtime.exceptionThrown") errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
  else if (m.method === "Log.entryAdded" && /Content Security Policy/.test(m.params.entry.text)) errors.push(m.params.entry.text);
};
const cdp = (method, params = {}) => new Promise((ok, no) => {
  const n = ++id;
  waiting.set(n, (m) => (m.error ? no(new Error(`${method}: ${m.error.message}`)) : ok(m.result)));
  ws.send(JSON.stringify({ id: n, method, params }));
});
const run = async (expression) => {
  const r = await cdp("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
};
const invoke = (cmd, args = {}) => run(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`);
await Promise.all([cdp("Runtime.enable"), cdp("Log.enable"), cdp("Page.enable")]);
const ALL = `[...document.querySelectorAll("button,a"), ...(document.querySelector("[data-testid=recap]")?.shadowRoot?.querySelectorAll("button") ?? [])]`;
/** Clique de verdade, no centro do botão com este nome. */
async function click(name, ms = 15_000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(300)) {
    const at = await run(`(() => { const e = ${ALL}.find((b) => (b.getAttribute("aria-label") ?? b.innerText).trim() === ${JSON.stringify(name)} && b.getBoundingClientRect().width); if (!e) return null; const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2]; })()`);
    if (!at) continue;
    for (const type of ["mousePressed", "mouseReleased"]) await cdp("Input.dispatchMouseEvent", { type, x: at[0], y: at[1], button: "left", clickCount: 1 });
    log("clique:", name);
    return true;
  }
  return false;
}
const must = (ok, what) => { if (!ok) { log("FALHOU:", what); process.exitCode = 1; throw new Error(what); } log("ok:", what); };
async function shot(name) {
  const { data } = await cdp("Page.captureScreenshot", { format: "jpeg", quality: 70 });
  writeFileSync(join(out, `${name}.jpg`), Buffer.from(data, "base64"));
  console.log(`IMAGEM ${name} ${data}`);
}
const toast = async (text) => {
  for (let i = 0; i < 40; i++) {
    const seen = await run(`document.querySelector("[data-testid=recap]")?.shadowRoot?.querySelector(".toast")?.textContent ?? ""`);
    if (seen) return log("aviso:", seen), seen === text;
    await sleep(250);
  }
  return false;
};
try {
  await click("Pular configuração");
  if (exe !== "-") {
    await invoke("start_import", { paths: [join(out, "hqs", "biblioteca")] });
    let comics = [];
    for (let i = 0; i < 60 && comics.filter((c) => c.coverKind !== "pending").length < 5; i++) {
      await sleep(1000);
      comics = await invoke("list_comics", { query: {} });
    }
    must(comics.length >= 5, `${comics.length} HQs importadas`);
    const year = new Date().getFullYear() - 1;
    for (const [i, { id: comic }] of comics.entries()) {
      const startedAt = new Date(year, 11, 5 + i, 21).getTime();
      await invoke("reading_log_record", { entry: { uid: `recap-${i}`, target: { kind: "comic", id: comic }, startedAt, endedAt: startedAt + 900_000, activeMs: 900_000, pages: 10, pageCount: 10, finished: true, mode: "single", utcOffset: -180 } });
    }
  }
  // Os avisos da primeira abertura ficam por cima do menu.
  const covered = `Boolean(document.querySelector("[role=dialog],dialog[open]"))`;
  for (let i = 0; i < 6; i++) {
    await sleep(1500);
    if (!(await run(covered))) continue;
    (await click("Começar a ler", 1000)) || (await click("Agora não", 1000)) || (await click("Fechar", 1000));
  }
  must(!(await run(covered)), "nenhuma janela por cima do menu");
  await shot("recap-inicio");
  must(await click("Recap"), "o Recap está no menu");
  const screens = `document.querySelector("[data-testid=recap]")?.shadowRoot?.querySelectorAll(".bar button").length ?? 0`;
  let n = 0;
  for (let i = 0; i < 60 && !n; i++) { await sleep(500); n = await run(screens); }
  must(n >= 4, `o Recap abriu com ${n} telas`);
  await sleep(4000);
  await shot("recap-0");
  for (let i = 1; i < n; i++) {
    for (const type of ["rawKeyDown", "keyUp"]) await cdp("Input.dispatchKeyEvent", { type, key: "ArrowRight", code: "ArrowRight", windowsVirtualKeyCode: 39 });
    await sleep(i === n - 1 ? 8000 : 3500);
    await shot(`recap-${i}`);
  }
  const image = join(out, "imagem.png");
  writeFileSync(pick, JSON.stringify({ paths: [image] }));
  must(await click("Salvar imagem"), "botão de salvar");
  must(await toast("Imagem salva"), "a imagem foi salva");
  if (exe !== "-") must(existsSync(image) && readFileSync(image).subarray(1, 4).toString() === "PNG", "o arquivo salvo é um PNG");
  await sleep(4000);
  await run(`document.querySelector("[data-testid=recap]").shadowRoot.querySelector(".toast").textContent = ""`);
  must(await click("Copiar imagem"), "botão de copiar");
  must(await toast("Imagem copiada"), "a imagem foi copiada");
  for (const type of ["rawKeyDown", "keyUp"]) await cdp("Input.dispatchKeyEvent", { type, key: "Escape", code: "Escape", windowsVirtualKeyCode: 27 });
  await sleep(1500);
  must(!(await run(`Boolean(document.querySelector("[data-testid=recap]"))`)), "Esc fecha o Recap");
  must(errors.length === 0, `nenhum erro na página ${errors.join(" | ").slice(0, 600)}`);
  log("TUDO CERTO");
} catch (e) {
  log("FALHOU:", e.message, errors.join(" | ").slice(0, 600));
  await shot("recap-falha").catch(() => undefined);
  process.exit(1);
}
process.exit(0);
