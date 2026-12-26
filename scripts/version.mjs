// Todo PR na main traz a versão nova, e os commits dizem qual: `feat` sobe a minor, `!` ou `BREAKING CHANGE:` sobe a major, o resto sobe a patch.
// A versão sai como prévia quando a main é promovida ao early-access e como oficial quando chega ao live (ver docs/RELEASING.md).
// Uso:
//   node scripts/version.mjs check [base]   confere os commits desde a base (padrão: origin/main) e se a versão do branch é a esperada
//   node scripts/version.mjs bump [base]    sobe a versão nos cinco arquivos e abre a entrada no CHANGELOG.md
//   node scripts/version.mjs title "<título>"  confere um título de PR
//   node scripts/version.mjs released <ref> confere se a ref (um merge na main) trouxe versão nova em relação ao primeiro pai
//   node scripts/version.mjs preview <X.Y.Z-ea.N>  põe o número da prévia no tauri.conf.json do desktop e no do Android, só para o build (sem commit)
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { ROOT, parseChangelog } from "./changelog.mjs";

export const TYPES = ["feat", "fix", "perf", "refactor", "style", "test", "docs", "build", "ci", "chore", "revert", "site"];
const LEVELS = ["patch", "minor", "major"];
const HEADER = new RegExp(`^(${TYPES.join("|")})(\\([^()\\s][^()]*\\))?(!)?: \\S`);

/** Lê a primeira linha e o corpo de um commit. Devolve `null` quando a primeira linha não segue o formato. */
export function parseCommit(message) {
  const [subject = "", ...rest] = message.replace(/\r\n/g, "\n").split("\n");
  const match = HEADER.exec(subject.trim());
  if (!match) return null;
  const body = rest.join("\n");
  const breaking = Boolean(match[3]) || /^BREAKING[ -]CHANGE: /m.test(body);
  return { type: match[1], breaking, level: breaking ? "major" : match[1] === "feat" ? "minor" : "patch" };
}

/** O maior nível entre os commits. */
export function bumpLevel(commits) {
  return commits.reduce((level, commit) => (LEVELS.indexOf(commit.level) > LEVELS.indexOf(level) ? commit.level : level), "patch");
}

export function nextVersion(current, level) {
  const match = /^(\d+)\.(\d+)\.(\d+)$/.exec(current);
  if (!match) throw new Error(`Versão fora do formato X.Y.Z: ${current}`);
  const [major, minor, patch] = match.slice(1).map(Number);
  if (level === "major") return `${major + 1}.0.0`;
  if (level === "minor") return `${major}.${minor + 1}.0`;
  return `${major}.${minor}.${patch + 1}`;
}

/** Compara duas versões X.Y.Z: negativo se `a` é menor, zero se iguais, positivo se `a` é maior. */
export function compareVersions(a, b) {
  const parts = (v) => v.split("-")[0].split(".").map(Number);
  const [x, y] = [parts(a), parts(b)];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return (x[i] ?? 0) - (y[i] ?? 0);
  return 0;
}

/** A maior versão publicada, ou `null` sem nenhuma. */
export function newestReleased(released) {
  return released.filter((v) => /^\d+\.\d+\.\d+$/.test(v)).reduce((best, v) => (best === null || compareVersions(v, best) > 0 ? v : best), null);
}

/** Os pacotes Rust do repositório: todos herdam a versão do `[workspace.package]` do Cargo.toml. */
export const CRATES = ["prancha", "prancha-android", "prancha-app", "prancha-core"];
const CRATES_PATTERN = `(?:${CRATES.join("|")})`;

/** A versão de cada pacote do repositório no Cargo.lock. */
function lockedCrates(lock) {
  const text = lock.replace(/\r\n/g, "\n");
  return Object.fromEntries(CRATES.map((name) => [`Cargo.lock (${name})`, new RegExp(`\\[\\[package\\]\\]\\nname = "${name}"\\nversion = "(.+)"`).exec(text)?.[1]]));
}

/** As cópias da versão, lidas de um conteúdo por arquivo. */
export function versionsIn(files) {
  const lock = JSON.parse(files["package-lock.json"]);
  return {
    "package.json": JSON.parse(files["package.json"]).version,
    "package-lock.json": lock.version,
    "package-lock.json (packages)": lock.packages?.[""]?.version,
    "apps/desktop/src-tauri/tauri.conf.json": JSON.parse(files["apps/desktop/src-tauri/tauri.conf.json"]).version,
    "Cargo.toml": /^version = "(.+)"/m.exec(files["Cargo.toml"])?.[1],
    ...lockedCrates(files["Cargo.lock"]),
  };
}

/** Troca a versão nos cinco arquivos, sem mexer em mais nada. */
export function withVersion(files, raw, to) {
  const from = raw.replace(/\./g, "\\.");
  const swap = (text, pattern) => {
    const next = text.replace(pattern, (whole) => whole.replace(raw, to));
    if (next === text) throw new Error(`Não achei a versão ${raw} para trocar.`);
    return next;
  };
  return {
    "package.json": swap(files["package.json"], new RegExp(`"version": "${from}"`)),
    "package-lock.json": swap(swap(files["package-lock.json"], new RegExp(`"version": "${from}"`)), new RegExp(`("packages": \\{\\s*"": \\{[^}]*?)"version": "${from}"`)),
    "apps/desktop/src-tauri/tauri.conf.json": swap(files["apps/desktop/src-tauri/tauri.conf.json"], new RegExp(`"version": "${from}"`)),
    "Cargo.toml": swap(files["Cargo.toml"], new RegExp(`^version = "${from}"`, "m")),
    "Cargo.lock": swap(files["Cargo.lock"], new RegExp(`name = "${CRATES_PATTERN}"\\r?\\nversion = "${from}"`, "g")),
  };
}

/** Abre a entrada da versão no topo do changelog, com as seções para preencher. */
export function withChangelogEntry(text, version, date) {
  if (parseChangelog(text).some((entry) => entry.version === version)) return text;
  const entry = [`## [${version}] - ${date}`, "", "Resumo da versão em uma ou duas frases.", "", "### Novidades", "", "- ", "", "### Melhorias", "", "- ", "", "### Correções", "", "- ", "", ""].join("\n");
  const at = text.indexOf("\n## [");
  return at < 0 ? `${text.trimEnd()}\n\n${entry}` : `${text.slice(0, at + 1)}${entry}${text.slice(at + 1)}`;
}

/**
 * O tauri.conf.json de uma prévia: o aplicativo e o instalador NSIS mostram 0.15.0-ea.2. O MSI só aceita números, então leva
 * 0.15.0.2. O Cargo.toml continua 0.15.0: é a versão que as extensões usam para saber se o Prancha é compatível.
 */
export function withPreview(tauriConf, version) {
  const match = /^(\d+\.\d+\.\d+)-ea\.(\d+)$/.exec(version);
  if (!match) throw new Error(`Versão de prévia fora do formato X.Y.Z-ea.N: ${version}`);
  const config = JSON.parse(tauriConf);
  if (config.version !== match[1]) throw new Error(`A prévia ${version} não é da versão do projeto (${config.version}).`);
  config.version = version;
  config.bundle.windows.wix = { ...config.bundle.windows.wix, version: `${match[1]}.${match[2]}` };
  return `${JSON.stringify(config, null, 2)}\n`;
}

/**
 * O mesmo para o Android, que lê a versão do package.json. Sem isto, o APK de uma prévia se diz 0.15.0 e nunca aceita a prévia
 * seguinte nem a 0.15.0 oficial. O versionCode sai só do X.Y.Z, e o Android instala por cima quando ele é igual.
 */
export function withAndroidPreview(tauriConf, version) {
  return `${JSON.stringify({ ...JSON.parse(tauriConf), version }, null, 2)}\n`;
}

/** Tudo o que a verificação do PR confere. Devolve a lista de problemas, vazia quando está tudo certo. */
export function review({ commits, baseVersion, headVersions, changelog, released = [] }) {
  const problems = [];
  const parsed = [];
  for (const { sha, message } of commits) {
    const commit = parseCommit(message);
    if (commit) parsed.push(commit);
    else problems.push(`O commit ${sha.slice(0, 7)} não segue o formato \`tipo: descrição\`: "${message.split("\n")[0]}". Tipos aceitos: ${TYPES.join(", ")}.`);
  }
  const level = bumpLevel(parsed);
  const expected = nextVersion(baseVersion, level);
  const versions = Object.entries(headVersions);
  const head = headVersions["package.json"];
  for (const [file, version] of versions) {
    if (version !== head) problems.push(`A versão em ${file} é ${version ?? "(não achei)"}, e a do package.json é ${head}.`);
  }
  if (!commits.length) problems.push("O PR não tem commits além da main.");
  else if (head !== expected) problems.push(`Pelos commits, a mudança é ${level}: a versão tem que ir de ${baseVersion} para ${expected}, e está em ${head}. Rode \`npm run version:bump\`.`);
  const newest = newestReleased(released);
  if (released.includes(head)) problems.push(`A ${head} já foi publicada. Traga a main para o branch e rode \`npm run version:bump\` de novo.`);
  else if (head && newest && compareVersions(head, newest) < 0) problems.push(`A ${head} é menor que a ${newest}, já publicada. Traga a main para o branch e rode \`npm run version:bump\` de novo.`);
  const entry = parseChangelog(changelog).find((e) => e.version === head);
  if (!entry) problems.push(`O CHANGELOG.md não tem a entrada \`## [${head}] - AAAA-MM-DD\`.`);
  else if (parseChangelog(changelog)[0].version !== head) problems.push(`A entrada da ${head} tem que ser a primeira do CHANGELOG.md.`);
  else if (!entry.sections.some((s) => s.items.some((item) => item.trim()))) problems.push(`A entrada da ${head} no CHANGELOG.md está sem itens.`);
  else if (entry.sections.some((s) => s.items.some((item) => !item.trim())) || entry.summary === "Resumo da versão em uma ou duas frases.") problems.push(`A entrada da ${head} no CHANGELOG.md ainda tem partes do modelo para preencher.`);
  return { problems, level, expected };
}

const FILES = ["package.json", "package-lock.json", "apps/desktop/src-tauri/tauri.conf.json", "Cargo.toml", "Cargo.lock"];
const git = (...args) => execFileSync("git", args, { cwd: ROOT, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });

/** Commits do branch que não estão na base, sem os merges. */
function commitsSince(base) {
  const out = git("log", "--no-merges", "--format=%H%x00%B%x1e", `${base}..HEAD`);
  return out
    .split("\x1e")
    .map((chunk) => chunk.trim())
    .filter(Boolean)
    .map((chunk) => {
      const [sha, message] = chunk.split("\x00");
      return { sha, message: message.trim() };
    });
}

// De outra ref só interessa a versão do package.json: os outros arquivos podem estar em outro lugar nela (antes do monorepo).
const versionAt = (ref) => JSON.parse(git("show", `${ref}:package.json`)).version;
const readHere = () => Object.fromEntries(FILES.map((file) => [file, readFileSync(join(ROOT, file), "utf8")]));
const released = () =>
  git("tag", "--list", "v*")
    .split("\n")
    .map((tag) => tag.trim().replace(/^v/, ""))
    .filter(Boolean);

function main([command, arg]) {
  if (command === "title") {
    const commit = parseCommit(arg ?? "");
    if (!commit) {
      console.error(`::error::O título do PR não segue o formato \`tipo: descrição\`. Tipos aceitos: ${TYPES.join(", ")}.`);
      process.exit(1);
    }
    console.log(`Título ok: ${commit.level}.`);
    return;
  }
  if (command === "released") {
    const before = versionAt(`${arg}^1`);
    const after = versionAt(arg);
    if (before === after) {
      console.error(`::error::Esta mudança entrou na main sem versão nova (continua ${after}), então não tem como sair no early-access nem no live. Abra um PR com \`npm run version:bump\` e as notas no CHANGELOG.md.`);
      process.exit(1);
    }
    if (compareVersions(after, before) < 0) {
      console.error(`::error::A versão desceu de ${before} para ${after}, então não tem como ser publicada. Abra um PR com \`npm run version:bump\` e as notas no CHANGELOG.md.`);
      process.exit(1);
    }
    console.log(`Versão nova: ${before} → ${after}.`);
    return;
  }
  if (command === "preview") {
    const file = join(ROOT, "apps", "desktop", "src-tauri", "tauri.conf.json");
    writeFileSync(file, withPreview(readFileSync(file, "utf8"), arg ?? ""));
    const android = join(ROOT, "apps", "android", "src-tauri", "tauri.conf.json");
    writeFileSync(android, withAndroidPreview(readFileSync(android, "utf8"), arg));
    console.log(`Prévia ${arg}: tauri.conf.json do desktop e do Android prontos para o build.`);
    return;
  }
  const base = arg ?? "origin/main";
  const baseVersion = versionAt(base);
  const commits = commitsSince(base);
  if (command === "bump") {
    const parsed = commits.map((c) => parseCommit(c.message)).filter(Boolean);
    const target = nextVersion(baseVersion, bumpLevel(parsed));
    const here = readHere();
    const current = versionsIn(here)["package.json"];
    if (current !== target) {
      const next = withVersion(here, current, target);
      for (const file of FILES) writeFileSync(join(ROOT, file), next[file]);
    }
    const changelogPath = join(ROOT, "CHANGELOG.md");
    const changelog = readFileSync(changelogPath, "utf8");
    // Uma entrada aberta para a versão antiga deste branch vira a da versão nova.
    const inBase = parseChangelog(git("show", `${base}:CHANGELOG.md`)).some((e) => e.version === current);
    const renamed = current !== target && !inBase ? changelog.replace(`## [${current}] - `, `## [${target}] - `) : changelog;
    writeFileSync(changelogPath, withChangelogEntry(renamed, target, new Date().toISOString().slice(0, 10)));
    console.log(`${baseVersion} → ${target} (${bumpLevel(parsed)}). Escreva as notas no CHANGELOG.md.`);
    return;
  }
  if (command === "check") {
    const { problems, level, expected } = review({ commits, baseVersion, headVersions: versionsIn(readHere()), changelog: readFileSync(join(ROOT, "CHANGELOG.md"), "utf8"), released: released() });
    for (const problem of problems) console.error(`::error::${problem}`);
    if (problems.length) process.exit(1);
    console.log(`Versão ok: ${baseVersion} → ${expected} (${level}), ${commits.length} commit(s).`);
    return;
  }
  console.error("Uso: node scripts/version.mjs check|bump [base] | title <título> | released <ref> | preview <X.Y.Z-ea.N>");
  process.exit(2);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main(process.argv.slice(2));
