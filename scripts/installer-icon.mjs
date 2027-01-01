// Gera o ícone do instalador do Windows (o do Prancha com o símbolo de download) a partir de dois desenhos em assets/:
// installer-icon.svg e, para 16 e 24 px, installer-icon-small.svg, com o símbolo maior e sem a linha de baixo.
// Uso: node scripts/installer-icon.mjs
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const CLI = join(ROOT, "node_modules", "@tauri-apps", "cli", "tauri.js");
const TARGET = join(ROOT, "apps", "desktop", "src-tauri", "icons", "installer.ico");

/** As imagens do .ico que o Tauri gera para um SVG: [{ size, entry (16 bytes do índice), data }]. */
function images(svg) {
  const out = mkdtempSync(join(tmpdir(), "prancha-icone-"));
  try {
    execFileSync(process.execPath, [CLI, "icon", join(ROOT, "assets", svg), "-o", out], { stdio: "pipe" });
    const ico = readFileSync(join(out, "icon.ico"));
    return Array.from({ length: ico.readUInt16LE(4) }, (_, i) => {
      const entry = Buffer.from(ico.subarray(6 + i * 16, 22 + i * 16));
      const offset = entry.readUInt32LE(12);
      return { size: entry[0] || 256, entry, data: ico.subarray(offset, offset + entry.readUInt32LE(8)) };
    });
  } finally {
    rmSync(out, { recursive: true, force: true });
  }
}

const all = [
  ...images("installer-icon-small.svg").filter(({ size }) => size <= 24),
  ...images("installer-icon.svg").filter(({ size }) => size > 24),
].sort((a, b) => a.size - b.size);

const header = Buffer.alloc(6);
header.writeUInt16LE(1, 2);
header.writeUInt16LE(all.length, 4);
let offset = 6 + all.length * 16;
for (const { entry, data } of all) {
  entry.writeUInt32LE(offset, 12);
  offset += data.length;
}
writeFileSync(TARGET, Buffer.concat([header, ...all.map(({ entry }) => entry), ...all.map(({ data }) => data)]));
console.log(`${TARGET}: ${all.map(({ size }) => size).join(", ")} px`);
