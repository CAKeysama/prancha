// As capas do Recap viram imagens locais (blob) antes de as telas abrirem: a câmera não para à espera de uma capa, e a
// imagem para compartilhar pode desenhar com elas. Uma capa que não veio ganha uma desenhada aqui, com o título.
import type { RecapHistory } from "@prancha/shared/domain/recap";
import { coverUrl, onlineCoverUrl } from "@prancha/shared/services/urls";

const TIMEOUT_MS = 7000;
/** As letras do Recap, como `document.fonts.load` pede. */
export const FONTS = { title: `400 80px "Dela Gothic One"`, text: `700 40px "Hanken Grotesk Variable"` };

/** Obra → endereço da capa no protocolo do Prancha. */
function sources(history: RecapHistory): Map<number, string> {
  const found = new Map<number, string>();
  history.works.forEach((work, i) => work.seriesId !== null && found.set(i, onlineCoverUrl(work.seriesId)));
  for (const [work, item] of history.readings) {
    const local = history.items[item]!.local;
    if (!found.has(work) && local && local.coverRev !== null) found.set(work, coverUrl(local.id, local.coverRev));
  }
  return found;
}

const SHADES = ["#1f6feb", "#8f1d0e", "#0e4a5c", "#5b2a86", "#7a4a12", "#1a6b45", "#9c2f5f", "#33415c"];

function drawn(title: string, seed: number): Promise<Blob | null> {
  const canvas = document.createElement("canvas");
  canvas.width = 400;
  canvas.height = 580;
  const ctx = canvas.getContext("2d");
  if (!ctx) return Promise.resolve(null);
  ctx.fillStyle = SHADES[seed % SHADES.length]!;
  ctx.fillRect(0, 0, 400, 580);
  ctx.fillStyle = "#ffffff1f";
  ctx.fillRect(28, 28, 210, 524);
  ctx.fillRect(254, 28, 118, 254);
  ctx.fillRect(254, 298, 118, 254);
  ctx.fillStyle = "#fff";
  ctx.font = `800 40px "Hanken Grotesk Variable", "Segoe UI", sans-serif`;
  const lines: string[] = [];
  for (const word of title.split(/\s+/)) {
    const last = lines.at(-1);
    if (last !== undefined && ctx.measureText(`${last} ${word}`).width < 320) lines[lines.length - 1] = `${last} ${word}`;
    else lines.push(word);
  }
  lines.slice(0, 7).forEach((line, i) => ctx.fillText(line, 40, 90 + i * 48, 320));
  return new Promise((done) => canvas.toBlob(done, "image/png"));
}

async function fetched(url: string): Promise<Blob | null> {
  const stop = new AbortController();
  const timer = setTimeout(() => stop.abort(), TIMEOUT_MS);
  try {
    const response = await fetch(url, { signal: stop.signal });
    return response.ok ? await response.blob() : null;
  } catch {
    return null;
  } finally {
    clearTimeout(timer);
  }
}

export interface Images {
  cover: (work: number) => string;
  pages: string[];
  release: () => void;
}

/** Só as obras e as páginas que as telas usam. */
export async function loadImages(history: RecapHistory, works: number[], pages: string[]): Promise<Images> {
  const from = sources(history);
  const urls = new Map<number, string>();
  const made: string[] = [];
  const keep = (blob: Blob) => {
    const url = URL.createObjectURL(blob);
    made.push(url);
    return url;
  };
  // As letras também vêm antes: a capa desenhada e o ajuste dos títulos à largura da tela medem com elas.
  await Promise.all([FONTS.title, FONTS.text].map((font) => document.fonts?.load(font))).catch(() => undefined);
  const covers = works.map(async (work) => {
    const url = from.get(work);
    const blob = (url ? await fetched(url) : null) ?? (await drawn(history.works[work]!.title, work));
    if (blob) urls.set(work, keep(blob));
  });
  const read = pages.map(async (url) => {
    const blob = await fetched(url);
    return blob && keep(blob);
  });
  await Promise.all(covers);
  const loaded = (await Promise.all(read)).filter((url) => url !== null);
  return { cover: (work) => urls.get(work) ?? "", pages: loaded, release: () => made.forEach((url) => URL.revokeObjectURL(url)) };
}
