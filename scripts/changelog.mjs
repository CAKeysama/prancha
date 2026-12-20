// O CHANGELOG.md é a fonte única das notas: daqui saem as releases do GitHub e a página de downloads.
// Uso: node scripts/changelog.mjs <versão> [SHA256SUMS.txt] [--desde <última versão oficial>]  (escreve as notas da release)
// A versão pode ser uma prévia (0.15.0-ea.2): as notas saem da entrada da 0.15.0. Com --desde, as notas reúnem também as versões
// que ficaram entre a última oficial e esta sem sair sozinhas (a main sobe a versão em todo PR; o live publica quando promovido).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const MONTHS = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];

export const ROOT = join(import.meta.dirname, "..");

/** `2026-11-01` vira `1 de novembro de 2026`. */
export function longDate(iso) {
  const [year, month, day] = iso.split("-").map(Number);
  return `${day} de ${MONTHS[month - 1]} de ${year}`;
}

/** Cada item ocupa uma linha só; um sumário é o texto entre o título da versão e a primeira seção. */
export function parseChangelog(text) {
  const versions = [];
  let version;
  let section;
  for (const raw of text.split(/\r?\n/)) {
    const line = raw.trim();
    const head = /^## \[(\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)\] - (\d{4}-\d{2}-\d{2})$/.exec(line);
    if (head) {
      version = { version: head[1], date: head[2], summary: "", sections: [] };
      section = undefined;
      versions.push(version);
    } else if (version && line.startsWith("### ")) {
      section = { title: line.slice(4), items: [] };
      version.sections.push(section);
    } else if (version && section && line.startsWith("- ")) {
      section.items.push(line.slice(2));
    } else if (version && !section && line) {
      version.summary = `${version.summary} ${line}`.trim();
    }
  }
  return versions;
}

export function readChangelog() {
  return parseChangelog(readFileSync(join(ROOT, "CHANGELOG.md"), "utf8"));
}

/** Lê um SHA256SUMS.txt (`hash  nome` ou `hash *nome`) como uma lista de arquivos. */
export function parseSums(text) {
  return text
    .split(/\r?\n/)
    .map((line) => /^([0-9a-f]{64})\s+\*?(.+)$/.exec(line.trim()))
    .filter(Boolean)
    .map(([, sha256, name]) => ({ name, sha256 }));
}

export function assetLabel(name) {
  if (name.endsWith("-setup.exe")) return "Instalador para Windows (recomendado)";
  if (name.endsWith(".msi")) return "Pacote MSI para Windows";
  if (name.endsWith(".apk")) return "App para Android (APK)";
  return name;
}

/** Compara duas versões pela parte X.Y.Z: negativo se `a` é menor, zero se iguais, positivo se `a` é maior. */
function compareCore(a, b) {
  const parts = (v) => v.split("-")[0].split(".").map(Number);
  const [x, y] = [parts(a), parts(b)];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return x[i] - y[i];
  return 0;
}

const SECTION_ORDER = ["Novidades", "Melhorias", "Correções", "Observações"];

/**
 * As entradas que uma publicação leva, da mais nova para a mais antiga: a da versão (sem o sufixo de prévia) e, com `since`,
 * as versões oficiais entre `since` e ela que não saíram sozinhas. Entradas de prévia no changelog (0.15.0-ea.1) ficam de fora.
 */
export function entriesFor(changelog, version, since) {
  const base = version.split("-")[0];
  const at = changelog.findIndex((e) => e.version === base);
  if (at < 0) return [];
  const entries = [changelog[at]];
  if (!since) return entries;
  for (const older of changelog.slice(at + 1)) {
    if (older.version.includes("-")) continue;
    if (compareCore(older.version, since) <= 0) break;
    entries.push(older);
  }
  return entries;
}

/** Junta várias entradas numa só: o resumo da mais nova e as seções somadas, na ordem de sempre. */
export function combineEntries(entries) {
  if (entries.length === 1) return entries[0];
  const [newest, ...older] = entries;
  const titles = [...SECTION_ORDER, ...entries.flatMap((e) => e.sections.map((s) => s.title))].filter((t, i, all) => all.indexOf(t) === i);
  const sections = titles
    .map((title) => ({ title, items: entries.flatMap((e) => e.sections.filter((s) => s.title === title).flatMap((s) => s.items)) }))
    .filter((s) => s.items.length);
  const list = older.map((e) => e.version);
  const joined = list.length === 1 ? list[0] : `${list.slice(0, -1).join(", ")} e ${list.at(-1)}`;
  const summary = `${newest.summary} Traz também o que entrou ${list.length === 1 ? "na versão" : "nas versões"} ${joined}, que não ${list.length === 1 ? "saiu sozinha" : "saíram sozinhas"}.`;
  return { ...newest, summary, sections };
}

/** A entrada que vira as notas de uma publicação. Uma prévia leva o aviso de prévia e a data de hoje. */
export function releaseEntry(changelog, version, since, today = new Date().toISOString().slice(0, 10)) {
  const entries = entriesFor(changelog, version, since);
  if (!entries.length) throw new Error(`A versão ${version.split("-")[0]} não está no CHANGELOG.md.`);
  const entry = combineEntries(entries);
  if (!version.includes("-")) return entry;
  const summary = `Prévia (acesso antecipado) da ${entry.version}, para teste. Não chega como atualização automática: instale por cima da versão oficial. ${entry.summary}`;
  return { ...entry, version, date: today, summary };
}

/** Notas em Markdown para a release: as seções do changelog e, quando há, os arquivos com seus SHA-256. */
export function releaseNotes(entry, files = []) {
  const parts = [`Lançada em ${longDate(entry.date)}.`, entry.summary];
  for (const { title, items } of entry.sections) {
    parts.push(`## ${title}`, items.map((item) => `- ${item}`).join("\n"));
  }
  if (files.length) {
    const rows = files.map(({ name, sha256 }) => `| ${assetLabel(name)} | \`${name}\` | \`${sha256}\` |`);
    parts.push("## Arquivos", ["| Tipo | Arquivo | SHA-256 |", "|---|---|---|", ...rows].join("\n"));
  }
  return `${parts.join("\n\n")}\n`;
}

/** Separa os argumentos posicionais do `--desde <versão>`. */
export function parseArgs(argv) {
  const args = [...argv];
  const at = args.indexOf("--desde");
  const since = at >= 0 ? args.splice(at, 2)[1] : undefined;
  return { positional: args, since: since || undefined };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const { positional, since } = parseArgs(process.argv.slice(2));
  const [wanted, sumsFile] = positional;
  const entry = releaseEntry(readChangelog(), wanted, since);
  process.stdout.write(releaseNotes(entry, sumsFile ? parseSums(readFileSync(sumsFile, "utf8")) : []));
}
