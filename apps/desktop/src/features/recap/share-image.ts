// A imagem para compartilhar, desenhada num canvas com o mesmo visual da última tela.
import { shareFacts, type RecapData } from "./scenes";

const W = 1080;
const H = 1752;
const PAD = 65;
const TITLE = `"Dela Gothic One", "Hanken Grotesk Variable", "Segoe UI", sans-serif`;
const TEXT = `"Hanken Grotesk Variable", "Segoe UI", sans-serif`;
const INK = "#0b0d14";

function logo(ctx: CanvasRenderingContext2D, x: number, y: number, size: number) {
  const s = size / 896;
  const box = (fill: string, left: number, top: number, width: number, height: number, radius: number) => {
    ctx.fillStyle = fill;
    ctx.beginPath();
    ctx.roundRect(x + left * s, y + top * s, width * s, height * s, radius * s);
    ctx.fill();
  };
  box("#1F6FEB", 0, 0, 896, 896, 200);
  box("#fff", 168, 160, 250, 576, 36);
  box("#fff", 478, 160, 250, 258, 36);
  box("#ffffffb8", 478, 478, 250, 258, 36);
}

/** Quebra em até `lines` linhas e encolhe até caber. Devolve as linhas e o tamanho usado. */
function wrap(ctx: CanvasRenderingContext2D, text: string, size: number, width: number, lines: number) {
  for (let px = size; ; px *= 0.94) {
    ctx.font = `400 ${px}px ${TITLE}`;
    const out: string[] = [];
    for (const part of text.split("\n")) {
      let line = "";
      for (const word of part.split(" ")) {
        const longer = line ? `${line} ${word}` : word;
        if (line && ctx.measureText(longer).width > width) {
          out.push(line);
          line = word;
        } else line = longer;
      }
      out.push(line);
    }
    if (px < 24 || (out.length <= lines && out.every((line) => ctx.measureText(line).width <= width))) return { lines: out.slice(0, lines), px };
  }
}

/** PNG em base64, sem o prefixo de data URL. */
export async function drawShareImage(data: RecapData, src: string): Promise<{ blob: Promise<Blob>; base64: () => string }> {
  const picture = new Image();
  picture.src = src;
  await Promise.all([picture.decode(), document.fonts?.load(`400 80px "Dela Gothic One"`), document.fonts?.load(`700 40px "Hanken Grotesk Variable"`)]);
  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext("2d")!;
  ctx.fillStyle = INK;
  ctx.fillRect(0, 0, W, H);

  // A arte cobre dois terços do alto, com o corte perto do topo, onde ficam os rostos.
  const area = H * 0.66;
  const scale = Math.max(W / picture.naturalWidth, area / picture.naturalHeight);
  const [width, height] = [picture.naturalWidth * scale, picture.naturalHeight * scale];
  ctx.save();
  ctx.beginPath();
  ctx.rect(0, 0, W, area);
  ctx.clip();
  ctx.drawImage(picture, (W - width) / 2, (area - height) * 0.3, width, height);
  ctx.restore();
  const shade = ctx.createLinearGradient(0, H * 0.34, 0, H * 0.655);
  shade.addColorStop(0, "#0b0d1400");
  shade.addColorStop(1, INK);
  ctx.fillStyle = shade;
  ctx.fillRect(0, H * 0.34, W, H * 0.66);
  const top = ctx.createLinearGradient(0, 0, 0, 220);
  top.addColorStop(0, "#0b0d14a0");
  top.addColorStop(1, "#0b0d1400");
  ctx.fillStyle = top;
  ctx.fillRect(0, 0, W, 220);

  logo(ctx, PAD, 62, 84);
  ctx.fillStyle = "#fff";
  ctx.font = `700 54px ${TEXT}`;
  ctx.fillText(`Prancha Recap ${data.recap.year}`, PAD + 108, 122);

  const { big, facts } = shareFacts(data);
  ctx.letterSpacing = "-0.045em";
  const number = wrap(ctx, big.value, 250, W - 2 * PAD, 1);
  ctx.fillText(number.lines[0]!, PAD - 6, 1168);
  ctx.letterSpacing = "0px";
  ctx.font = `700 48px ${TEXT}`;
  ctx.fillText(big.label, PAD, 1238);

  const column = (W - 2 * PAD) / 2;
  facts.forEach(({ value, label }, i) => {
    const x = PAD + (i % 2) * (column + 20);
    const base = i < 2 ? 1446 : 1642;
    ctx.letterSpacing = "-0.045em";
    const isNumber = /^[\d.]+$/.test(value);
    const { lines, px } = wrap(ctx, value, isNumber ? 118 : 84, column - 20, isNumber ? 1 : 2);
    lines.forEach((line, k) => ctx.fillText(line, x, base - (lines.length - 1 - k) * px));
    ctx.letterSpacing = "0px";
    ctx.font = `700 42px ${TEXT}`;
    ctx.fillText(label, x, base + 54);
  });
  return {
    blob: new Promise((done, fail) => canvas.toBlob((blob) => (blob ? done(blob) : fail(new Error("sem imagem"))), "image/png")),
    base64: () => canvas.toDataURL("image/png").split(",")[1]!,
  };
}
