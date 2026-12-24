// Monta o site em site/: ícone, página de downloads e, no HTML, a versão, os links, os tamanhos e os SHA-256 da release
// mais recente publicada no GitHub. O Android só aparece quando essa release traz o APK.
// Uso: npm run site:build  (o pages.yml roda sozinho depois de cada versão e de cada mudança no site)
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { buildDownloads, megabytes } from "./build-downloads.mjs";
import { ROOT } from "./changelog.mjs";

const SUFFIX = { exe: "-setup.exe", msi: ".msi", apk: ".apk" };

/**
 * Preenche o HTML do site com a release. As marcas ficam nos próprios elementos:
 * `data-download` (href), `data-size` e `data-sha` (texto), `data-fill="version"` e `data-android` (some sem APK).
 */
export function fillSite(html, release) {
  const files = Object.fromEntries(Object.entries(SUFFIX).map(([kind, suffix]) => [kind, release.assets.find((a) => a.name.endsWith(suffix))]));
  if (!files.exe?.sha256 || !files.msi?.sha256) throw new Error(`A release ${release.tag} está sem instaladores ou sem SHA256SUMS.txt.`);
  const apk = files.apk?.sha256 ? files.apk : null;
  return html
    .replace(/<([a-z]+)\b([^>]*?)\sdata-download="(\w+)"([^>]*?)\shref="[^"]*"/g, (tag, name, before, kind, after) => {
      const file = files[kind];
      return file ? `<${name}${before} data-download="${kind}"${after} href="${file.url}"` : tag;
    })
    .replace(/(<[a-z]+\b[^>]*\sdata-size="(\w+)"[^>]*>)[^<]*/g, (all, open, kind) => (files[kind] ? `${open}${megabytes(files[kind].size)}` : all))
    .replace(/(<[a-z]+\b[^>]*\sdata-sha="(\w+)"[^>]*>)[^<]*/g, (all, open, kind) => (files[kind]?.sha256 ? `${open}${files[kind].sha256}` : all))
    .replace(/(<[a-z]+\b[^>]*\sdata-fill="version"[^>]*>)[^<]*/g, `$1${release.version}`)
    .replace(/<([a-z]+)\b([^>]*\sdata-android)( hidden)?([^>]*)>/g, (_, name, before, _hidden, after) => `<${name}${before}${apk ? "" : " hidden"}${after}>`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const site = join(ROOT, "site");
  // A versão vem da release, não do package.json: entre o merge de uma versão nova e a release dela, o site segue na anterior.
  const manifest = await buildDownloads();
  const release = manifest.releases[0];
  if (!release) throw new Error("Nenhuma versão publicada ainda.");
  // As fontes do site ficam no git, em site/fonts; as capturas mostram obras de terceiros e ficam fora do git, em site/assets/telas.
  mkdirSync(join(site, "assets"), { recursive: true });
  copyFileSync(join(ROOT, "assets", "app-icon.svg"), join(site, "assets", "favicon.svg"));
  const html = fillSite(readFileSync(join(site, "index.html"), "utf8"), release);
  writeFileSync(join(site, "index.html"), html);
  const android = html.includes('data-android hidden') ? "sem APK" : "com APK";
  console.log(`site/ pronto: Prancha ${release.version}, ${android}`);
}
