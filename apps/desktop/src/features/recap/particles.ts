// Poeira, neve, vagalumes e brasas: pontos desenhados num canvas por cima da pintura.
export const PARTICLES = {
  poeira: { count: 46, colors: ["#ffd27a", "#ffb04a", "#fff1c9"], speed: -0.22, size: [0.8, 2.6], glow: true },
  luz: { count: 30, colors: ["#fff", "#fff3c4"], speed: -0.1, size: [0.8, 2.2], glow: true },
  neve: { count: 90, colors: ["#fff", "#dff6ff"], speed: 0.75, size: [0.8, 3.2], glow: false },
  vagalume: { count: 34, colors: ["#bfe6ff", "#ffc1d0", "#fff"], speed: -0.13, size: [0.8, 2.4], glow: true },
  brasa: { count: 80, colors: ["#ffb13d", "#ff6a1f", "#ffe08a"], speed: -1.5, size: [0.7, 2.8], glow: true },
} as const;
export type ParticleKind = keyof typeof PARTICLES;

/** Devolve o passo da animação: instante e tempo desde o último quadro, em segundos. */
export function particles(canvas: HTMLCanvasElement, kind: ParticleKind): ((t: number, dt: number) => void) | null {
  const { count, colors, speed, size, glow } = PARTICLES[kind];
  const ctx = canvas.getContext("2d");
  if (!ctx) return null;
  const W = canvas.clientWidth;
  const H = canvas.clientHeight;
  const density = Math.min(devicePixelRatio || 1, 1.5);
  canvas.width = W * density;
  canvas.height = H * density;
  ctx.scale(density, density);
  ctx.globalCompositeOperation = glow ? "lighter" : "source-over";
  const dots = Array.from({ length: Math.round(count * Math.min(2, Math.max(1, W / 500))) }, () => ({
    x: Math.random() * W,
    y: Math.random() * H,
    r: size[0] + Math.random() ** 2 * (size[1] - size[0]),
    color: colors[Math.floor(Math.random() * colors.length)]!,
    pace: 0.5 + Math.random(),
    phase: Math.random() * 6.3,
  }));
  const dot = (x: number, y: number, r: number, alpha: number) => {
    ctx.globalAlpha = alpha;
    ctx.beginPath();
    ctx.arc(x, y, r, 0, 7);
    ctx.fill();
  };
  return (t, dt) => {
    ctx.clearRect(0, 0, W, H);
    for (const d of dots) {
      const frames = dt * 60;
      d.y += speed * d.pace * (0.5 + d.r / 2) * frames;
      d.x += Math.sin(t * 0.8 + d.phase) * 0.3 * d.pace * frames;
      if (d.y < -9 || d.y > H + 9) {
        d.y = d.y < 0 ? H + 8 : -8;
        d.x = Math.random() * W;
      }
      const alpha = kind === "neve" ? 0.85 : (0.35 + 0.55 * (0.5 + 0.5 * Math.sin(t * 1.9 * d.pace + d.phase))) * (kind === "brasa" ? Math.min(1, (d.y / H) * 1.5) : 1);
      ctx.fillStyle = d.color;
      if (glow) dot(d.x, d.y, d.r * 4, Math.max(0, alpha * 0.16));
      dot(d.x, d.y, d.r, Math.max(0, alpha));
    }
  };
}
