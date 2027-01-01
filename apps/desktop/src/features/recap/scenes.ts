// As telas do Recap: o HTML e a animação de cada uma. Todo texto que vem de fora (títulos, autores, gêneros) passa por
// `esc`. Uma tela sem dado não entra em `buildScenes`.
import { gsap } from "gsap";
import {
  MONTHS,
  PROFILES,
  PROFILE_TEXTS,
  WEEKDAYS,
  chapterWord,
  dateOfDay,
  daysInMonth,
  firstDay,
  formatAmount,
  formatCount,
  formatDay,
  formatDuration,
  formatRange,
  monthOfDay,
  plural,
  profileProof,
  roundHours,
  weekdayOfDay,
  wholeDays,
  yearOfDay,
  type ProfileId,
  type Recap,
  type RecapHistory,
  type RecapMoment,
} from "@prancha/shared/domain/recap";
import { GENRE_ART, PROFILE_ART, art, seasonOf } from "./art";
import type { Images } from "./covers";
import type { ParticleKind } from "./particles";

export interface RecapData {
  recap: Recap;
  history: RecapHistory;
  images: Images;
  /** Outros anos com Recap, para trocar na capa. */
  years: number[];
  /** No computador a imagem é copiada; no Android abre o compartilhar. */
  shares: boolean;
}

type Timeline = gsap.core.Timeline;

export interface Scene {
  id: string;
  name: string;
  /** Classes a mais na tela. */
  look?: string;
  /** Cor da barra de progresso em telas claras. */
  ink?: string;
  fx?: ParticleKind;
  /** O que gira sem parar. */
  spin?: string;
  /** Textos que encolhem até caber: seletor e altura máxima, em fração da tela (em pé, deitada). */
  fit?: Array<[selector: string, portrait: number, landscape: number]>;
  html: (land: boolean, w: number, h: number) => string;
  enter: (t: Timeline, e: HTMLElement, land: boolean, w: number, h: number) => void;
  idle?: (t: Timeline, e: HTMLElement) => void;
}

export const $ = <T extends Element = HTMLElement>(selector: string, root: ParentNode): T => root.querySelector<T>(selector)!;
export const $$ = <T extends Element = HTMLElement>(selector: string, root: ParentNode): T[] => [...root.querySelectorAll<T>(selector)];

const ENTITIES: Record<string, string> = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
export const esc = (text: string) => text.replace(/[&<>"']/g, (c) => ENTITIES[c]!);
/** Títulos de light novel passam de cem letras: o começo basta para reconhecer a obra. */
export const short = (title: string, max = 54) => (title.length <= max ? title : `${title.slice(0, max).replace(/\s+\S*$/, "")}…`);

export const LOGO =
  '<svg viewBox="64 64 896 896" aria-hidden="true"><rect x="64" y="64" width="896" height="896" rx="200" fill="#1F6FEB"/><rect x="232" y="224" width="250" height="576" rx="36" fill="#fff"/><rect x="542" y="224" width="250" height="258" rx="36" fill="#fff"/><rect x="542" y="542" width="250" height="258" rx="36" fill="#fff" fill-opacity=".72"/></svg>';
const icon = (body: string) => `<svg viewBox="0 0 24 24" aria-hidden="true">${body}</svg>`;
export const ICONS = {
  close: icon('<path d="M18 6 6 18M6 6l12 12"/>'),
  prev: icon('<path d="m15 18-6-6 6-6"/>'),
  next: icon('<path d="m9 18 6-6-6-6"/>'),
  grid: icon('<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/>'),
  save: icon('<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3"/>'),
  share: icon('<circle cx="18" cy="5" r="3"/><circle cx="6" cy="12" r="3"/><circle cx="18" cy="19" r="3"/><path d="m8.6 13.5 6.8 4M15.4 6.5l-6.8 4"/>'),
  copy: icon('<rect x="8" y="8" width="14" height="14" rx="2"/><path d="M4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2"/>'),
  again: icon('<path d="M3 12a9 9 0 1 0 9-9 9.7 9.7 0 0 0-6.7 2.7L3 8M3 3v5h5"/>'),
};

const words = (text: string) =>
  text
    .split(" ")
    .map((word) => `<span class="w"><span>${esc(word).replace("º", '<span class="ord">o</span>')}</span></span>`)
    .join(" ");
const letters = (text: string) => [...text].map((c) => `<span class="w"><span>${c}</span></span>`).join("");
const caption = (title: string, text = "") => `<div class="tx"><h2>${words(title)}</h2>${text ? `<p>${esc(text)}</p>` : ""}</div>`;
const num = (value: number) => `<span class="num" data-n="${value}">${formatCount(value)}</span>`;
/** Uma pintura em duas camadas, com algo entre o fundo e a personagem. */
const layers = (name: string, back: number, front: number, between = "") =>
  `<div class="pl" style="--d:${back}"><img class="pt bgp soft" src="${art(`${name}-b`)}" alt=""></div>${between}<div class="pl" style="--d:${front}"><img class="pt fgp" src="${art(`${name}-f`)}" alt=""></div>`;
const book = (src: string, look = "", style = "") =>
  `<div class="bk ${look}" style="--im:url('${src}');${style}"><div class="k"></div><div class="p"></div><div class="e"></div><img class="f" src="${src}" alt=""><div class="l"></div></div>`;

/** Números que sobem até o valor. */
function count(el: HTMLElement, duration: number, ease = "power3.out") {
  const at = { value: 0 };
  return gsap.to(at, { value: Number(el.dataset.n), duration, ease, onUpdate: () => void (el.textContent = formatCount(Math.round(at.value))) });
}
function rise(e: HTMLElement) {
  const t = gsap.timeline();
  t.from($$(".tx .w>span", e), { yPercent: 118, duration: 0.7, stagger: 0.06, ease: "back.out(1.4)" }, 0);
  if ($(".tx p", e)) t.from($(".tx p", e), { opacity: 0, y: 14, duration: 0.5 }, 0.3);
  return t;
}

/** Quadros cortados na diagonal. A inclinação não muda a área: cada fatia fica do tamanho do número dela. */
function slash(parts: number[], W: number, H: number, land: boolean, slant: number, gutter: number) {
  const length = land ? W : H;
  const cross = land ? H : W;
  const all = parts.reduce((a, b) => a + b, 0);
  let passed = 0;
  return parts.map((value, i) => {
    const a = (passed / all) * length;
    const b = ((passed += value) / all) * length;
    const last = i === parts.length - 1;
    const s0 = i ? (i % 2 ? slant : -slant) : 0;
    const s1 = last ? 0 : (i + 1) % 2 ? slant : -slant;
    const g0 = i ? gutter / 2 : 0;
    const g1 = last ? 0 : gutter / 2;
    const points = land
      ? [[a + s0 + g0, 0], [b + s1 - g1, 0], [b - s1 - g1, cross], [a - s0 + g0, cross]]
      : [[0, a + s0 + g0], [cross, a - s0 + g0], [cross, b - s1 - g1], [0, b + s1 - g1]];
    return { a, b, clip: `polygon(${points.map((point) => point.map((n) => `${n.toFixed(1)}px`).join(" ")).join(",")})` };
  });
}

/** A carta de um perfil, com a pintura em camadas e o brilho de carta rara. */
export function profileCard(id: ProfileId, extra = "") {
  const look = PROFILE_ART[id];
  const { name } = PROFILE_TEXTS[id];
  const longest = Math.max(...name.split("\n").map((line) => line.length));
  const image = (file: string, z: number, fade: boolean) =>
    `<img class="${fade ? "fa" : ""}" src="${art(file)}" alt="" style="--z:${z};--ar:${look.ratio};--fo:${look.focus};--y:${look.down ?? 0}">`;
  const backZ = look.backZ ?? look.z;
  return `<div class="foil" style="--c:${look.sky}">${extra}<div class="fr">${image(look.back, backZ, backZ + (look.down ?? 0) < 100)}<div class="ti g${look.dark ? " dk" : ""}" style="--ts:${look.name ?? Math.min(0.25, 1.27 / longest).toFixed(3)}">${name.replace("\n", "<br>")}</div>${look.front ? image(look.front, look.z, false) : ""}<div class="ho"></div><div class="bd"></div></div></div>`;
}
/** Todas as cartas, a da pessoa primeiro. */
export const gallery = (mine: ProfileId) =>
  [mine, ...PROFILES.filter((id) => id !== mine)].map((id) => `<div class="${id === mine ? "meu" : ""}">${profileCard(id)}<p>${PROFILE_TEXTS[id].rule}</p></div>`).join("");

const clock = (minutes: number) => `${Math.floor(minutes / 60)}h${String(minutes % 60).padStart(2, "0")}`;
const capital = (text: string) => text[0]!.toUpperCase() + text.slice(1);
const TOP_COLORS = ["#37d6ee", "#ffc02e", "#ff8f5c", "#a98bff", "#ff5b4d"];

/** As artes da imagem para compartilhar. */
export function shareArts({ recap, history, images }: RecapData) {
  const covers = recap.works.slice(0, 2).map((work) => ({ src: images.cover(work), name: history.works[work]!.title }));
  return [...covers.filter((cover) => cover.src), { src: art("capa-m"), name: "Pintura" }];
}

/** Os números da imagem para compartilhar: o grande e até quatro embaixo. */
export function shareFacts({ recap, history }: RecapData) {
  const hours = recap.timed ? roundHours(recap.total) : 0;
  const big = hours >= 1 ? { value: formatCount(hours), label: `${hours === 1 ? "hora" : "horas"} lendo quadrinhos` } : { value: formatCount(recap.chapters), label: `${chapterWord(recap, recap.chapters)} no ano` };
  const facts = [
    recap.top !== null && { value: short(history.works[recap.top]!.title, 34), label: "obra do ano" },
    { value: PROFILE_TEXTS[recap.profile.id].name, label: "perfil" },
    hours >= 1 ? { value: formatCount(recap.chapters), label: chapterWord(recap, recap.chapters) } : { value: formatCount(recap.works.length), label: recap.works.length === 1 ? "obra" : "obras" },
    recap.streak ? { value: formatCount(recap.streak.days), label: "dias seguidos" } : { value: formatCount(recap.days), label: recap.days === 1 ? "dia com leitura" : "dias com leitura" },
  ].filter((fact) => fact !== false);
  return { big, facts };
}

/** As obras de que alguma tela mostra a capa. */
export function coverWorks(recap: Recap): number[] {
  const shown = [
    ...recap.works.slice(0, 16),
    ...(recap.months?.works ?? []),
    ...(recap.author?.works.slice(0, 2) ?? []),
    ...(recap.genres?.map((genre) => genre.work) ?? []),
    ...recap.returns.map((entry) => entry.work),
    ...(recap.edges ? [recap.edges.first.work, recap.edges.last.work] : []),
    ...(recap.marathon ? [recap.marathon.work] : []),
  ];
  return [...new Set(shown.filter((work) => work !== null))];
}

export function buildScenes(data: RecapData): Scene[] {
  const { recap, history, images, years } = data;
  const { cover } = images;
  const title = (work: number) => history.works[work]!.title;
  const scenes: Scene[] = [];
  const digits = String(recap.year);

  scenes.push({
    id: "capa",
    name: "Capa",
    fx: "poeira",
    html: () =>
      `${layers("capa", -7, 13, `<div class="hero g" aria-hidden="true"><div>${letters(digits.slice(0, 2))}</div><div>${letters(digits.slice(2))}</div></div><div class="glow"></div>`)}<canvas class="fx"></canvas><div class="dn"></div><div class="brand">${LOGO}<div><h1>Prancha Recap</h1>${recap.whole ? "" : `<small>${formatRange(recap.from, recap.to)}</small>`}</div></div>${
        years.length ? `<div class="anos">${years.map((year) => `<button data-year="${year}" aria-label="Recap de ${year}">${year}</button>`).join("")}</div>` : ""
      }`,
    enter: (t, e) => {
      t.from($(".bgp", e), { scale: 1.25, duration: 2.4, ease: "power3.out" }, 0)
        .from($(".fgp", e), { yPercent: 26, scale: 1.14, duration: 1.5, ease: "power4.out" }, 0.1)
        .from($$(".hero .w>span", e), { yPercent: 118, rotation: 8, duration: 0.9, stagger: 0.09, ease: "back.out(1.5)" }, 0.35)
        .from($(".glow", e), { opacity: 0, duration: 1.4 }, 0.7)
        .from($(".brand svg", e), { scale: 0, rotation: -90, duration: 0.7, ease: "back.out(2)" }, 1)
        .from($$(".brand h1,.brand small", e), { x: -30, opacity: 0, duration: 0.6, stagger: 0.1, ease: "power3.out" }, 1.1);
      if (years.length) t.from($(".anos", e), { opacity: 0, duration: 0.5 }, 1.5);
    },
    idle: (t, e) => void t.to($(".glow", e), { opacity: 0.62, scale: 1.08, duration: 1.7 }, 0).to($(".fgp", e), { scale: 1.018, duration: 3.2 }, 0),
  });

  // Horas lendo. Sem tempo medido, os dias com leitura.
  const hours = roundHours(recap.total);
  const [read, unit, context] = !recap.timed
    ? [recap.days, recap.days === 1 ? "dia com leitura" : "dias com leitura", recap.whole ? "" : `Desde ${formatDay(recap.from)}, quando o Prancha começou a contar`]
    : hours >= 1
      ? [hours, hours === 1 ? "hora lendo" : "horas lendo", wholeDays(recap.total) ?? `Em ${plural(recap.days, "dia", "dias")} com leitura`]
      : [Math.max(1, Math.round(recap.total / 60_000)), "minutos lendo", `Em ${plural(recap.days, "dia", "dias")} com leitura`];
  scenes.push({
    id: "horas",
    name: capital(unit),
    ink: "#3a1408",
    fx: "luz",
    html: () => `${layers("horas", -6, 11, `<div class="hero g">${num(read)}</div>`)}<canvas class="fx"></canvas><div class="dn"></div>${caption(unit, context)}`,
    enter: (t, e) =>
      void t
        .from($(".bgp", e), { scale: 1.18, duration: 2.2, ease: "power3.out" }, 0)
        .from($(".fgp", e), { yPercent: 18, scale: 1.1, duration: 1.4, ease: "power4.out" }, 0)
        .from($(".hero", e), { yPercent: 75, opacity: 0, duration: 1.1, ease: "power4.out" }, 0.3)
        .add(count($("[data-n]", e), 1.6), 0.3)
        .add(rise(e), 1),
    idle: (t, e) => void t.to($(".fgp", e), { scale: 1.016, duration: 3 }, 0),
  });

  // A pilha: páginas, ou capítulos quando as páginas não foram contadas.
  const volumes = recap.pages ? Math.round(recap.pages / 200) : 0;
  const chapterName = chapterWord(recap, recap.chapters);
  scenes.push({
    id: "pilha",
    name: "Capítulos e obras",
    html: () => {
      const top = recap.works.slice(0, 16);
      const size = 22;
      const volume = (i: number) => {
        const work = top[i === size - 1 ? 0 : (i * 5 + 3) % top.length]!;
        return `<div class="vo" style="--im:url('${cover(work)}');--y:${20 + ((i * 13) % 60)}%"><span class="a">${esc(title(work))}</span><span class="b"></span><img class="c" src="${cover(work)}" alt=""></div>`;
      };
      const works = `<span><b class="g">${num(recap.works.length)}</b>${recap.works.length === 1 ? "obra" : "obras"}</span>`;
      return `<div class="v3"><div class="tow" aria-hidden="true">${Array.from({ length: size }, (_, i) => volume(i)).join("")}</div></div><div class="up"></div><div class="dn"></div><div class="hd"><div class="g">${num(recap.pages ?? recap.chapters)}</div><p>${
        recap.pages ? (volumes >= 2 ? `páginas, uma pilha de ${formatCount(volumes)} volumes` : "páginas") : chapterName
      }</p></div><div class="ft">${recap.pages ? `<span><b class="g">${num(recap.chapters)}</b>${chapterName}</span>` : ""}${works}</div>`;
    },
    enter: (t, e, land, W, H) => {
      const step = (land ? 0.04 : 0.07) * W;
      const volumes = $$(".vo", e);
      const tower = $(".tow", e);
      volumes.forEach((volume, i) => gsap.set(volume, { y: -i * step, rotationY: Math.sin(i * 2.7) * 6, x: Math.sin(i * 4.1) * step * 0.35 }));
      gsap.set(tower, { rotationX: -17, rotationY: -34, y: H * (land ? 0.3 : 0.39) + (volumes.length - 1) * step });
      t.from(tower, { y: H * 0.66, rotationY: -74, duration: 2.7, ease: "power2.inOut" }, 0)
        .from(volumes, { y: (i: number) => -i * step - H * 0.75, opacity: 0, duration: 0.5, stagger: 2.1 / volumes.length, ease: "power2.in" }, 0)
        .from($(".hd", e), { y: 30, opacity: 0, duration: 0.6, ease: "power3.out" }, 0.2)
        .add(count($(".hd [data-n]", e), 2.5, "power2.inOut"), 0.2)
        .from($$(".ft>span", e), { y: 40, opacity: 0, duration: 0.6, stagger: 0.14, ease: "power3.out" }, 2.2)
        .add($$(".ft [data-n]", e).map((el) => count(el, 0.9)), 2.2);
    },
    idle: (t, e) => void t.to($(".tow", e), { rotationY: "+=9", duration: 4.5 }, 0),
  });

  if (recap.months) {
    const { first, values, works, top } = recap.months;
    const most = values[top]!;
    const season = seasonOf(first + top);
    const shown = (value: number) => (recap.timed ? (roundHours(value) ? formatCount(roundHours(value)) : "") : value ? formatCount(value) : "");
    scenes.push({
      id: "mes",
      name: "Mês do ano",
      look: season.name,
      fx: season.fx,
      html: () =>
        `<div class="pl" style="--d:-8"><img class="fill zo" src="${art(season.image)}" alt="" style="inset:-3%;width:106%;height:106%;object-position:${season.position}"></div><canvas class="fx"></canvas><div class="tt"><h2>${words(capital(MONTHS[first + top]!))}</h2><p>foi o seu mês, com ${formatAmount(recap, most)}</p></div><ol class="shelf" aria-hidden="true">${values
          .map((value, i) => {
            const work = works[i];
            return `<li class="${i === top ? "top" : value ? "" : "vazio"}" style="--v:${Math.max(0.03, value / most)};${work === null || work === undefined ? "--im:none" : `--im:url('${cover(work)}')`}"><span class="${i === top ? "g" : ""}">${shown(value)}${i === top && recap.timed && shown(value) ? " h" : ""}</span><b>${MONTHS[first + i]![0]!.toUpperCase()}</b></li>`;
          })
          .join("")}</ol><div class="plank"></div>`,
      fit: [[".tt h2", 0.17, 0.24]],
      enter: (t, e) =>
        void t
          .from($(".zo", e), { scale: 1.2, duration: 2.6, ease: "power3.out" }, 0)
          .from($(".plank", e), { scaleX: 0, duration: 0.6, ease: "power3.inOut" }, 0)
          .from($$(".shelf li:not(.top)", e), { y: -500, opacity: 0, rotation: (i: number) => (i % 2 ? 9 : -9), duration: 0.62, stagger: 0.06, ease: "bounce.out" }, 0.25)
          .from($(".shelf .top", e), { y: -700, duration: 0.85, ease: "bounce.out" }, 1.15)
          .from($$(".shelf li>*", e), { opacity: 0, duration: 0.3, stagger: 0.02 }, 1.4)
          .from($$(".tt .w>span", e), { yPercent: 115, duration: 0.8, ease: "back.out(1.5)" }, 1.5)
          .from($(".tt p", e), { opacity: 0, y: 16, duration: 0.5 }, 1.9),
    });
  }

  if (recap.top !== null) {
    const work = recap.top;
    const chapters = recap.chaptersOf.get(work) ?? 0;
    const chaptersText = `${formatCount(chapters)} ${chapterWord(recap, chapters)}`;
    scenes.push({
      id: "obra",
      name: "Obra do ano",
      spin: ".rays",
      fit: [[".tx h2", 0.19, 0.34]],
      html: () =>
        `<img class="blur" src="${cover(work)}" alt=""><div class="rays"></div><div class="sd"></div><div class="v3">${book(cover(work))}</div><div class="dn"></div><div class="tx"><h2>${words(short(title(work)))}</h2><p>Sua obra do ano, com ${recap.timed ? `${formatAmount(recap, recap.weights[0]!)} e ${chaptersText}` : chaptersText}</p></div>`,
      enter: (t, e) => {
        const cover = $(".bk", e);
        gsap.set(cover, { rotationY: -24, rotationX: 5 });
        t.from($(".blur", e), { scale: 1.5, duration: 2 }, 0)
          .from($(".rays", e), { opacity: 0, scale: 0.5, rotation: -50, duration: 1.6, ease: "power3.out" }, 0)
          .from(cover, { rotationY: -384, y: e.clientHeight * 0.7, scale: 0.5, duration: 1.9, ease: "power4.out" }, 0)
          .from($(".sd", e), { opacity: 0, duration: 0.8 }, 0.8)
          .add(rise(e), 1.3);
      },
      idle: (t, e) => void t.to($(".bk", e), { rotationY: -15, rotationX: 2, y: -7, duration: 3 }, 0),
    });
  }

  const five = recap.works.slice(0, 5).filter((_, i) => recap.weights[i]! > 0);
  if (five.length >= 3) {
    const amount = (value: number) => (recap.timed ? (roundHours(value) ? `${formatCount(roundHours(value))} h` : `${Math.max(1, Math.round(value / 60_000))} min`) : formatCount(value));
    const abbreviation = recap.comicsOnly ? chapterWord(recap, recap.weights[0]!) : "cap.";
    scenes.push({
      id: "cinco",
      name: "As mais lidas",
      html: (land) => {
        const places: Array<[string, string, string, number]> = land
          ? [["23cqw", "0cqw", "1cqh", 1], ["18cqw", "-16cqw", "-5cqh", 0.9], ["18cqw", "16cqw", "-5cqh", 0.9], ["14.5cqw", "-16.5cqw", "34cqh", 1], ["14.5cqw", "16.5cqw", "34cqh", 1]]
          : ([[46, 0, 10, 1], [37, -26, 0, 0.9], [37, 26, 0, 0.9], [31, -27.5, 45, 1], [31, 27.5, 45, 1]] as const).map(([w, x, y, b]) => [`calc(${w}*var(--u))`, `calc(${x}*var(--u))`, `calc(${y}*var(--u))`, b]);
        const books = five.map((work, i) => book(cover(work), `k${i}`, `--w:${places[i]![0]};--dx:${places[i]![1]};--dy:${places[i]![2]};--br:${places[i]![3]}`));
        return `<div class="v3" aria-hidden="true">${books.reverse().join("")}</div><ol class="rank">${five
          .map((work, i) => `<li style="--w:${(recap.weights[i]! / recap.weights[0]!) * 100}%;--c:${TOP_COLORS[i]}"><span class="g">${i + 1}</span><span class="clamp">${esc(short(title(work)))}</span><span class="num">${amount(recap.weights[i]!)}${i || recap.timed ? "" : ` ${abbreviation}`}</span></li>`)
          .join("")}</ol>`;
      },
      enter: (t, e, _land, W, H) => {
        const turn = [-6, 22, -22, 26, -26];
        five
          .map((_, i) => i)
          .reverse()
          .forEach((i, k) => {
            const el = $(`.k${i}`, e);
            gsap.set(el, { rotationY: turn[i], z: [40, -60, -60, 10, 10][i], rotationZ: [0, -4, 4, -7, 7][i] });
            t.from(el, { x: [0, 0.5, -0.5, 0.8, -0.8][i]! * W, y: -0.6 * H, rotationY: turn[i]! + (i % 2 ? -160 : 160), duration: 1.1, ease: "power3.out" }, k * 0.13);
          });
        t.from($$(".rank li", e), { x: -40, opacity: 0, duration: 0.5, stagger: { each: 0.11, from: "end" }, ease: "power3.out" }, 0.8).fromTo(
          $$(".rank li", e),
          { "--k": 0 },
          { "--k": 1, duration: 0.8, stagger: { each: 0.11, from: "end" }, ease: "power2.out" },
          1,
        );
      },
      idle: (t, e) => void t.to($$(".bk", e), { y: -6, duration: 2.4, stagger: 0.25 }, 0),
    });
  }

  if (recap.author) {
    const { name, works, chapters, others } = recap.author;
    const two = works.length > 1;
    scenes.push({
      id: "autor",
      name: "Autor do ano",
      look: two ? "" : "um",
      fit: [[".nm h2", 0.17, 0.3]],
      html: () =>
        `<div class="dots"></div><div class="v3" aria-hidden="true">${two ? book(cover(works[1]!), "b2") : ""}${book(cover(works[0]!), "b1")}</div><div class="nm"><h2>${words(short(name, 30))}</h2><p>foi quem você mais leu: ${formatCount(chapters)} ${chapterWord(recap, chapters)}</p></div><ol class="outros">${others
          .map((other) => `<li style="--w:${(other.chapters / chapters) * 100}%"><span class="clamp">${esc(other.name)}</span><span class="num">${formatCount(other.chapters)}</span></li>`)
          .join("")}</ol>`,
      enter: (t, e, _land, W) => {
        gsap.set($(".b1", e), { rotationY: two ? 22 : -14, rotationZ: two ? -6 : 3, rotationX: 4 });
        t.from($(".dots", e), { opacity: 0, scale: 1.4, duration: 1.4 }, 0);
        if (two) {
          gsap.set($(".b2", e), { rotationY: -24, rotationZ: 7, rotationX: 4 });
          t.from($(".b2", e), { x: 0.8 * W, rotationY: -190, duration: 1.1, ease: "power3.out" }, 0.05);
        }
        t.from($(".b1", e), { x: -0.8 * W, rotationY: 190, duration: 1.1, ease: "power3.out" }, 0.2)
          .from($$(".nm .w>span", e), { yPercent: 118, duration: 0.8, stagger: 0.07, ease: "back.out(1.5)" }, 0.75)
          .from($(".nm p", e), { opacity: 0, y: 16, duration: 0.5 }, 1.05)
          .from($$(".outros li", e), { opacity: 0, x: -30, duration: 0.45, stagger: 0.09, ease: "power3.out" }, 1.15)
          .fromTo($$(".outros li", e), { "--k": 0 }, { "--k": 1, duration: 0.8, stagger: 0.09, ease: "power2.out" }, 1.3);
      },
      idle: (t, e) => {
        t.to($(".b1", e), { rotationY: two ? 14 : -6, y: -8, duration: 3 }, 0);
        if (two) t.to($(".b2", e), { rotationY: -16, y: 8, duration: 3 }, 0);
      },
    });
  }

  if (recap.genres) {
    const { genres } = recap;
    const painted = new Set<string>();
    const pictures = genres.map(({ key, work }) => {
      const found = GENRE_ART[key];
      if (!found || painted.has(found[0])) return { src: cover(work), position: "50% 25%" };
      painted.add(found[0]);
      return { src: art(found[0]), position: found[1] };
    });
    scenes.push({
      id: "gen",
      name: "Gêneros",
      html: (land, W, H) => {
        const slant = land ? H * 0.045 : W * 0.05;
        // Uma fatia fina demais não teria onde pôr o nome.
        const sizes = genres.map((genre) => Math.max(genre.share, land ? 12 : 10));
        return slash(sizes, W, H, land, slant, 10)
          .map(({ a, b, clip }, i) => {
            const { label, share } = genres[i]!;
            const spill = (land ? H * 0.05 : W * 0.06) + 14;
            const image = land ? `left:${a - spill}px;width:${b - a + 2 * spill}px;height:100%` : `top:${a - spill}px;height:${b - a + 2 * spill}px`;
            const place = land ? `left:${a + (i ? (i % 2 ? -1 : 1) * H * 0.036 + H * 0.03 : W * 0.02)}px;bottom:7cqh;max-width:${b - a - H * 0.05}px` : `top:${(a + b) / 2 + (i ? 0 : H * 0.02)}px;transform:translateY(-50%)`;
            return `<div class="sl" style="--cp:${clip}"><img src="${pictures[i]!.src}" alt="" style="${image};object-position:${pictures[i]!.position}"><div class="sh"></div><div class="lb" style="--fs:${land ? Math.min(3.6, Math.max(2.1, share / 10.5)) : Math.min(4, Math.max(1.7, share / 12 + 0.75))}em;${place}"><span class="g">${share}%</span>${esc(label)}</div></div>`;
          })
          .join("");
      },
      enter: (t, e, land) =>
        $$(".sl", e).forEach((slice, i) => {
          t.from(slice, { [land ? "yPercent" : "xPercent"]: (i % 2 ? 1 : -1) * 104, duration: 0.75, ease: "power4.out" }, i * 0.1)
            .from($("img", slice), { scale: 1.5, duration: 1.7, ease: "power3.out" }, i * 0.1)
            .from($(".lb", slice), { opacity: 0, x: -26, duration: 0.5, ease: "power3.out" }, 0.55 + i * 0.1);
        }),
      idle: (t, e) => void t.to($$(".sl img", e), { scale: 1.07, duration: 5, stagger: 0.3 }, 0),
    });
  }

  if (recap.hour) {
    const { values, top, weekday, weekdayValue } = recap.hour;
    const most = values[top]!;
    const day = top >= 6 && top < 18;
    scenes.push({
      id: "hora",
      name: "Horário favorito",
      fx: "vagalume",
      html: () =>
        `<div class="pl lk" style="--d:-8"><img class="pt soft" src="${art("lago")}" alt=""></div><div class="up"></div><canvas class="fx"></canvas><div class="dn"></div><div class="pl" style="--d:6"><div class="dial">${values.map((value, i) => `<i class="bar${i === top ? " top" : ""}" style="--v:${value / most};--i:${i}"></i>`).join("")}<div class="moon${day ? " sol" : ""}"><div class="g">${top} h</div></div></div></div>${caption("É a sua hora de ler", `E ${WEEKDAYS[weekday]} é o seu dia: ${formatAmount(recap, weekdayValue)} no ano`)}`,
      enter: (t, e) =>
        void t
          .from($(".pt", e), { scale: 1.16, duration: 2.4, ease: "power3.out" }, 0)
          .from($(".moon", e), { scale: 0, duration: 0.9, ease: "back.out(1.5)" }, 0.1)
          .from($(".dial", e), { rotation: -70, duration: 1.9, ease: "power3.out" }, 0.1)
          .from($(".moon .g", e), { opacity: 0, rotation: 70, duration: 1.5, ease: "power3.out" }, 0.5)
          .fromTo($$(".dial .bar", e), { "--v": -0.17, opacity: 0 }, { "--v": (i: number) => values[i]! / most, opacity: 1, duration: 0.6, stagger: 0.045, ease: "back.out(2)" }, 0.35)
          .add(rise(e), 1.3),
      idle: (t, e) => void t.to($(".dial .top", e), { boxShadow: "0 0 48px #ff7d9c", duration: 1.3 }, 0).to($(".moon", e), { scale: 1.03, duration: 2.6 }, 0),
    });
  }

  if (recap.marathon) {
    const { chapters, work, otherWorks, day, ms } = recap.marathon;
    // As páginas dos capítulos que estão no aparelho. Sem elas, as capas do ano.
    const reel = images.pages.length >= 3 ? images.pages : recap.works.slice(0, 6).map(cover);
    const where = otherWorks ? `${short(title(work), 40)} e mais ${plural(otherWorks, "obra", "obras")}` : short(title(work), 40);
    scenes.push({
      id: "mara",
      name: "Maior maratona",
      html: (land) => {
        const columns = Array.from({ length: land ? 4 : 3 }, (_, c) => Array.from({ length: 6 }, (_, i) => reel[(i * (c % 2 ? 5 : 1) + c * 2) % reel.length]!));
        return `<div class="v3" aria-hidden="true"><div class="strips">${columns.map((column) => `<div>${[...column, ...column].map((src) => `<img src="${src}" alt="">`).join("")}</div>`).join("")}</div></div><div class="spd"></div><div class="vg"></div><div class="hero g">${num(chapters)}</div>${caption(`${chapterWord(recap, chapters)} de uma vez`, `${where}, ${formatDay(day)}, ${WEEKDAYS[weekdayOfDay(day)]}${ms ? `: ${formatDuration(ms)}` : ""}`)}`;
      },
      enter: (t, e) => {
        gsap.set($(".strips", e), { rotationX: 24, rotationZ: -13, scale: 1.02 });
        $$(".strips>div", e).forEach((strip, i) => t.fromTo(strip, { yPercent: i % 2 ? -58 : 0 }, { yPercent: i % 2 ? -12 : -46, duration: 3.1, ease: "expo.out" }, 0));
        t.fromTo($(".spd", e), { opacity: 1, yPercent: -10 }, { opacity: 0, yPercent: 10, duration: 1.5, ease: "power2.in" }, 0)
          .from($(".hero", e), { scale: 2.6, opacity: 0, duration: 0.7, ease: "power4.out" }, 0.15)
          .add(count($("[data-n]", e), 1.9), 0.15)
          .add(rise(e), 1.3);
      },
      idle: (t, e) => $$(".strips>div", e).forEach((strip, i) => t.to(strip, { yPercent: i % 2 ? "+=4" : "-=4", duration: 14, ease: "none" }, 0)),
    });
  }

  if (recap.streak) {
    const { days, from, to } = recap.streak;
    const first = yearOfDay(recap.from) === recap.year ? monthOfDay(recap.from) : 0;
    const calendar = () => {
      let out = "";
      for (let month = first; month <= monthOfDay(recap.to); month++) {
        const start = firstDay(recap.year) + Array.from({ length: month }, (_, m) => daysInMonth(recap.year, m)).reduce((a, b) => a + b, 0);
        for (let date = 0; date < 31; date++) {
          const day = start + date;
          out += `<i class="${date >= daysInMonth(recap.year, month) ? "z" : day >= from && day <= to ? "q" : recap.readDays.has(day) ? "r" : ""}"></i>`;
        }
      }
      return out;
    };
    scenes.push({
      id: "seq",
      name: "Dias seguidos",
      fx: "brasa",
      html: () =>
        `<div class="pl lk" style="--d:-6"><img class="pt bgp soft" src="${art("sequencia-b")}" alt=""></div><div class="hero g">${num(days)}</div><div class="pl" style="--d:12"><img class="pt fgp" src="${art("sequencia-f")}" alt=""></div><div class="dn"></div><canvas class="fx"></canvas><div class="cal" aria-hidden="true">${calendar()}</div>${caption("dias seguidos", capital(`de ${formatRange(from, to)}`))}`,
      enter: (t, e) => {
        const number = $("[data-n]", e);
        const at = { value: 0 };
        t.from($(".bgp", e), { scale: 1.25, duration: 2.2, ease: "power3.out" }, 0)
          .from($(".fgp", e), { yPercent: 14, scale: 1.16, duration: 1.5, ease: "power4.out" }, 0)
          .from($(".hero", e), { yPercent: 60, opacity: 0, duration: 1, ease: "power4.out" }, 0.25)
          .from($$(".cal i:not(.q)", e), { opacity: 0, duration: 0.25, stagger: { amount: 0.7 } }, 0.3)
          .fromTo($$(".cal .q", e), { backgroundColor: "#ffffff24", boxShadow: "0 0 0px #ff7a1c" }, { backgroundColor: "#ffc247", boxShadow: "0 0 9px #ff7a1c", duration: 0.16, stagger: 1.7 / days, ease: "none" }, 0.9)
          .fromTo(at, { value: 0 }, { value: days, duration: 1.7, ease: "none", onUpdate: () => void (number.textContent = formatCount(Math.round(at.value))) }, 0.9)
          .add(rise(e), 1.5);
      },
      idle: (t, e) => void t.to($(".hero", e), { textShadow: "0 0 .55em #ff4d12cc", duration: 1.1 }, 0).to($(".fgp", e), { scale: 1.018, duration: 2.8 }, 0),
    });
  }

  if (recap.returns.length) {
    const entries = recap.returns;
    const line = (entry: (typeof entries)[number]) =>
      entry.kind === "reread" ? `Releu ${formatCount(entry.chapters)} ${chapterWord(recap, entry.chapters)}` : entry.kind === "back" ? `Voltou após ${plural(entry.days, "dia", "dias")}` : `Parou no capítulo ${entry.number}`;
    scenes.push({
      id: "volta",
      name: "Idas e voltas",
      fit: [[".in h2", 0.2, 0.3]],
      html: (land, W, H) =>
        slash(entries.map(() => 1), W, H, land, land ? H * 0.05 : W * 0.045, 10)
          .map(({ a, b, clip }, i) => {
            const entry = entries[i]!;
            const middle = (a + b) / 2;
            const place = land ? `--tx:${a + W * 0.035}px;--cx:${a + W * (i ? 0.07 : 0.05)}px` : `--cy:${middle}px;--ty:${middle}px`;
            const copies = entry.kind === "reread" ? [3, 2, 1, 0] : [0];
            return `<div class="vt ${entry.kind}" style="--cp:${clip};${place}"><img class="bl" src="${cover(entry.work)}" alt="">${copies.map((k) => `<img class="cv c${k}" src="${cover(entry.work)}" alt="">`).join("")}<div class="in"><h2>${words(line(entry).replace(/ (\S+) (dias?|capítulos?|HQs?)$/, " $1\u00a0$2").replace(/capítulo (\S+)$/, "capítulo\u00a0$1"))}</h2><p class="clamp">${esc(short(title(entry.work)))}</p></div></div>`;
          })
          .join(""),
      enter: (t, e, land, W) => {
        if (!land) gsap.set($$(".cv,.in", e), { yPercent: -50 });
        $$(".vt", e).forEach((row, i) =>
          t
            .from(row, { [land ? "yPercent" : "xPercent"]: i % 2 ? 104 : -104, duration: 0.8, ease: "power4.out" }, i * 0.12)
            .from($$(".in .w>span", row), { yPercent: 118, duration: 0.6, stagger: 0.06, ease: "back.out(1.4)" }, 0.6 + i * 0.18)
            .from($(".in p", row), { opacity: 0, duration: 0.4 }, 0.95 + i * 0.18),
        );
        const fan = land ? W * 0.028 : W * 0.045;
        $$(".reread .cv", e)
          .reverse()
          .forEach((copy, k) => t.fromTo(copy, { x: 0, rotation: 0 }, { x: land ? k * fan : -k * fan, rotation: land ? k * 4 : -k * 5, scale: 1 - k * 0.05, duration: 0.9, ease: "back.out(1.6)" }, 0.9));
        const back = $(".back .cv", e);
        if (back)
          t.fromTo(back, { filter: "grayscale(1) brightness(.35)", rotation: -16, scale: 0.84 }, { filter: "grayscale(0) brightness(1)", rotation: 4, scale: 1, duration: 1.3, ease: "power2.inOut" }, 1.1).fromTo($(".back .bl", e), { opacity: 0.2 }, { opacity: 1, duration: 1.3 }, 1.1);
        const stopped = $(".stopped .cv", e);
        if (stopped) t.fromTo(stopped, { rotation: 0 }, { rotation: 14, y: land ? 26 : 16, transformOrigin: "100% 100%", filter: "grayscale(.85) brightness(.6)", duration: 1, ease: "bounce.out" }, 1.5);
      },
    });
  }

  if (recap.edges) {
    const { first, last } = recap.edges;
    const describe = ({ minutes, work, item }: RecapMoment) => {
      const { title: chapter, number } = history.items[item]!;
      const what = number ? `capítulo ${number}` : chapter === title(work) ? "" : short(chapter, 30);
      return [clock(minutes), short(title(work), 40), what].filter(Boolean).join(", ");
    };
    scenes.push({
      id: "ponta",
      name: "Primeira e última leitura",
      fit: [[".in h2", 0.24, 0.34]],
      html: (land, W, H) => {
        const cuts = slash([1, 1], W, H, land, land ? H * 0.1 : W * 0.11, 10);
        return [first, last]
          .map((edge, i) => {
            const shade = i ? "#0a0620" : "#050a14";
            const gradient = `linear-gradient(transparent ${land ? 45 : i ? 66 : 20}%,${shade}f2 ${land ? 92 : i ? 97 : 50}%)`;
            const image = land ? `left:${i ? W * 0.45 : -W * 0.02}px;width:${W * 0.58}px;height:100%` : `top:${i ? H * 0.43 : 0}px;height:${H * 0.57}px`;
            const text = land ? `left:${i ? W * 0.56 : W * 0.07}px;right:auto;max-width:${W * 0.38}px;bottom:10cqh` : i ? "bottom:5cqh" : `bottom:${H * 0.5 + W * 0.14}px`;
            return `<div class="pn" style="--cp:${cuts[i]!.clip};--gr:${gradient}"><img class="im" src="${cover(edge.work)}" alt="" style="${image};object-position:50% 22%"><div class="sh"></div><div class="in" style="${text}"><h2>${words(`${dateOfDay(edge.day) === 1 ? "1º" : dateOfDay(edge.day)} de ${MONTHS[monthOfDay(edge.day)]}`)}</h2><p>${esc(describe(edge))}</p></div></div>`;
          })
          .join("");
      },
      enter: (t, e, land) =>
        $$(".pn", e).forEach((panel, i) =>
          t
            .from(panel, { [land ? "xPercent" : "yPercent"]: i ? 100 : -100, duration: 0.9, ease: "power4.out" }, 0)
            .from($(".im", panel), { scale: 1.35, duration: 2, ease: "power3.out" }, 0)
            .from($$(".w>span", panel), { yPercent: 118, duration: 0.7, stagger: 0.07, ease: "back.out(1.5)" }, 0.6 + i * 0.45)
            .from($("p", panel), { opacity: 0, y: 14, duration: 0.5 }, 0.95 + i * 0.45),
        ),
      idle: (t, e) => void t.to($$(".im", e), { scale: 1.06, duration: 6 }, 0),
    });
  }

  scenes.push({
    id: "perfil",
    name: "Seu perfil de leitura",
    fx: "vagalume",
    html: () =>
      `<img class="bl" src="${art(PROFILE_ART[recap.profile.id].back)}" alt=""><canvas class="fx"></canvas><div class="v3">${profileCard(recap.profile.id, `<div class="ve">${LOGO}</div>`)}</div><div class="dn"></div>${caption(PROFILE_TEXTS[recap.profile.id].title, profileProof(recap))}<button class="ic todos" data-do="gallery" aria-label="Ver todos os perfis">${ICONS.grid}</button>`,
    enter: (t, e, _land, _w, H) => {
      const card = $(".foil", e);
      gsap.set(card, { rotationY: -10, rotationX: 5 });
      t.from(card, { rotationY: -550, y: -0.7 * H, scale: 0.6, duration: 2.2, ease: "power4.out" }, 0)
        .fromTo($(".ho", e), { opacity: 0.9 }, { opacity: 0.26, duration: 1.4 }, 1.1)
        .from($(".ti", e), { y: 40, opacity: 0, duration: 0.8, ease: "back.out(1.6)" }, 1.2)
        .add(rise(e), 1.5);
    },
    idle: (t, e) => void t.to($(".foil", e), { rotationY: 11, rotationX: -3, duration: 3.2 }, 0).to($(".ho", e), { backgroundPosition: "120% 50%,0 0", duration: 3.2 }, 0),
  });

  const arts = shareArts(data);
  const { big, facts } = shareFacts(data);
  scenes.push({
    id: "fim",
    name: "Imagem para compartilhar",
    fit: [[".bd .x:nth-of-type(2) b", 0.062, 0.07], [".bd .x:nth-of-type(3) b", 0.062, 0.07]],
    html: () =>
      `<img class="bl" src="${arts[0]!.src}" alt=""><div class="img"><img class="ph" src="${arts[0]!.src}" alt=""><div class="gr"></div><div class="yr">${LOGO}Prancha Recap ${recap.year}</div><div class="bd"><span class="t"><b class="g">${big.value}</b>${big.label}</span>${facts
        .map(({ value, label }) => `<span class="${/^[\d.]+$/.test(value) ? "" : "x"}"><b class="g">${esc(value).replace("\n", "<br>")}</b>${label}</span>`)
        .join("")}</div></div><div class="ctl">${arts
        .map(({ src, name }, i) => `<button class="sw" data-do="art" data-art="${i}" aria-label="Arte: ${esc(name)}" aria-pressed="${!i}"><img src="${src}" alt=""></button>`)
        .join("")}<hr><button class="ic" data-do="save" aria-label="Salvar imagem">${ICONS.save}</button><button class="ic main" data-do="share" aria-label="${data.shares ? "Compartilhar" : "Copiar imagem"}">${data.shares ? ICONS.share : ICONS.copy}</button><button class="ic" data-do="again" aria-label="Ver de novo">${ICONS.again}</button></div><p class="cr">Pinturas: David Revoy, Pepper&amp;Carrot, CC BY 4.0, recortadas</p>`,
    enter: (t, e, _land, _w, H) =>
      void t
        .from($(".img", e), { y: 0.6 * H, rotation: -9, scale: 0.8, duration: 1.1, ease: "back.out(1.2)" }, 0)
        .from($$(".img .bd>span", e), { opacity: 0, y: 18, duration: 0.45, stagger: 0.08, ease: "power3.out" }, 0.6)
        .from($$(".ctl button", e), { scale: 0, duration: 0.45, stagger: 0.06, ease: "back.out(2)" }, 0.9)
        .from($(".cr", e), { opacity: 0, duration: 0.5 }, 1.3),
  });
  return scenes;
}
