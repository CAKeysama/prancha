// O palco do Recap: as telas são quadros de uma prancha só, percorrida em zigue-zague por uma câmera (GSAP). Antes da
// última tela a câmera se afasta e mostra o ano inteiro. Cuida também do toque, do teclado e das trocas de tamanho.
import { gsap } from "gsap";
import { particles } from "./particles";
import { $, $$, ICONS, LOGO, buildScenes, gallery, shareArts, type RecapData } from "./scenes";

export interface StageEvents {
  close: () => void;
  year: (year: number) => void;
  save: (art: string) => void;
  share: (art: string) => void;
  /** A galeria de perfis abriu ou fechou: o Voltar do Android fecha ela antes de sair da tela. */
  overlay: (open: boolean) => void;
}

const MARGIN = 8;
const GAP = 16;

export function mountStage(root: HTMLElement, data: RecapData, events: StageEvents): { toast: (text: string) => void; destroy: () => void } {
  const scenes = buildScenes(data);
  const last = scenes.length - 1;
  const columns = scenes.length < 9 ? 3 : 4;
  const rows = Math.ceil((scenes.length + 1) / columns);
  const calm = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const off = new AbortController();
  const listen = { signal: off.signal };

  root.innerHTML = `<div class="cam"><div class="board"></div></div><nav class="bar" aria-label="Telas do Recap">${scenes
    .map((scene, i) => `<button data-go="${i}" aria-label="${scene.name}"><i></i></button>`)
    .join("")}</nav><button class="nav prev" aria-label="Tela anterior">${ICONS.prev}</button><button class="nav next" aria-label="Próxima tela">${ICONS.next}</button><button class="ic close" aria-label="Fechar o Recap">${ICONS.close}</button><dialog class="gal" aria-label="Todos os perfis"><button class="ic x" aria-label="Fechar">${ICONS.close}</button><div class="grid">${gallery(data.recap.profile.id)}</div></dialog><p class="toast" role="status"></p>`;
  const cam = $(".cam", root);
  const board = $(".board", root);
  const bar = $(".bar", root);
  const prev = $<HTMLButtonElement>(".prev", root);
  const next = $<HTMLButtonElement>(".next", root);
  const gal = $<HTMLDialogElement>(".gal", root);
  const marks = $$<HTMLButtonElement>("button", bar);

  const view = { x: 0, y: 0, scale: 1, roll: 0, turn: 0 };
  let W = 0;
  let H = 0;
  let PW = 0;
  let PH = 0;
  let current = 0;
  let wanted = 0;
  let chosenArt = 0;
  let sections: HTMLElement[] = [];
  let timelines: gsap.core.Timeline[] = [];
  let idle: gsap.core.Timeline | null = null;
  let spin: gsap.core.Tween | null = null;
  let travel: gsap.core.Timeline | null = null;
  let step: ((t: number, dt: number) => void) | null = null;

  const cell = (i: number) => {
    const row = Math.floor(i / columns);
    const column = i % columns;
    return [row % 2 ? columns - 1 - column : column, row] as const;
  };
  const corner = (i: number) => {
    const [column, row] = cell(i);
    return [column * (PW + GAP), row * (PH + GAP)] as const;
  };
  const center = (i: number) => {
    const [left, top] = corner(i);
    return [left + PW / 2, top + PH / 2] as const;
  };
  const draw = () => {
    board.style.transform = `translate(${W / 2}px,${H / 2}px) rotateY(${view.turn}deg) scale(${view.scale}) rotate(${view.roll}deg) translate(${-view.x}px,${-view.y}px)`;
  };
  const show = (visible: (i: number) => boolean) => sections.forEach((section, i) => section.classList.toggle("live", visible(i)));
  const rest = () => {
    idle?.pause(0).kill();
    spin?.kill();
    idle = spin = step = null;
  };

  const play = (i: number) => {
    const scene = scenes[i]!;
    const section = sections[i]!;
    const timeline = timelines[i]!;
    rest();
    if (calm) {
      timeline.progress(1);
      return;
    }
    timeline
      .eventCallback("onComplete", () => {
        if (current !== i || !scene.idle) return;
        idle = gsap.timeline({ repeat: -1, yoyo: true, defaults: { ease: "sine.inOut" } });
        scene.idle(idle, section);
      })
      .restart();
    if (scene.spin) spin = gsap.to($(scene.spin, section), { rotation: "+=360", duration: 90, ease: "none", repeat: -1, delay: 1.7 });
    if (scene.fx) step = particles($<HTMLCanvasElement>(".fx", section), scene.fx);
  };
  const mark = (i: number) => {
    marks.forEach((button, j) => {
      button.classList.toggle("ok", j <= i);
      if (j === i) button.setAttribute("aria-current", "true");
      else button.removeAttribute("aria-current");
    });
    const ink = scenes[i]!.ink ?? "#fff";
    bar.style.color = ink;
    $(".close", root).style.color = ink;
    prev.disabled = i === 0;
    next.disabled = i === last;
    sections.forEach((section, j) => (section.inert = j !== i));
  };
  /** As pinturas da próxima tela ficam prontas antes de a câmera chegar nela. */
  const warm = (i: number) => sections[i] && $$<HTMLImageElement>("img", sections[i]).forEach((image) => void image.decode?.().catch(() => undefined));

  const go = (to: number) => {
    const i = Math.max(0, Math.min(last, to));
    wanted = i;
    const [x, y] = center(i);
    if (i === current) {
      gsap.to(view, { x, y, scale: 1, roll: 0, turn: 0, duration: 0.35, overwrite: true, onUpdate: draw });
      return;
    }
    const from = current;
    current = i;
    mark(i);
    rest();
    travel?.kill();
    gsap.killTweensOf(view);
    timelines[i]!.pause(0);
    if (calm) {
      Object.assign(view, { x, y, scale: 1, roll: 0, turn: 0 });
      draw();
      show((j) => j === i);
      timelines[i]!.progress(1);
      return;
    }
    const sideways = x - center(from)[0];
    const near = Math.abs(i - from) === 1;
    const arrived = () => {
      show((j) => j === i);
      timelines[from]?.pause();
      root.classList.remove("far");
      warm(i + 1);
    };
    travel = gsap.timeline({ onUpdate: draw, onComplete: arrived });
    if (i === last && near) {
      // Antes da última tela, o ano inteiro numa prancha só.
      timelines.forEach((timeline, j) => j !== i && timeline.progress(1));
      show(() => true);
      root.classList.add("far");
      const width = columns * (PW + GAP) + GAP;
      const height = rows * (PH + GAP) + GAP;
      const scale = Math.min(W / width, H / height) * 0.985;
      travel
        .to(view, { x: width / 2 - GAP, y: height / 2 - GAP, scale, roll: 0, duration: 1.9, ease: "power3.inOut" })
        .to(view, { scale: scale * 1.03, duration: 1.1, ease: "none" })
        .to(view, { x, y, scale: 1, duration: 1.35, ease: "power3.inOut" })
        .call(() => play(i), undefined, 3.75);
      return;
    }
    show((j) => j === i || j === from);
    root.classList.remove("far");
    const duration = near ? 1.05 : 1.3;
    const way = Math.sign(sideways);
    travel
      .to(view, { x, y, duration, ease: "power3.inOut" }, 0)
      .to(view, { scale: near ? 0.8 : 0.5, roll: way ? -way * 1.6 : 1.6, turn: way * 9, duration: duration * 0.45, ease: "power2.out" }, 0)
      .to(view, { scale: 1, roll: 0, turn: 0, duration: duration * 0.55, ease: "power2.inOut" }, duration * 0.45)
      .call(() => play(i), undefined, duration * 0.5);
  };

  /** Encolhe a letra até o texto caber na largura e na altura dadas. */
  const fit = (section: HTMLElement, selector: string, share: number) => {
    for (const el of $$(selector, section)) {
      let size = parseFloat(getComputedStyle(el).fontSize);
      while (size > 12 && (el.scrollWidth > el.clientWidth + 1 || el.offsetHeight > PH * share)) {
        size *= 0.93;
        el.style.fontSize = `${size}px`;
      }
    }
  };
  const build = () => {
    W = root.clientWidth;
    H = root.clientHeight;
    const land = W > H * 1.1;
    PW = W - 2 * MARGIN;
    PH = H - 2 * MARGIN;
    root.classList.toggle("land", land);
    root.classList.remove("far");
    rest();
    travel?.kill();
    timelines.forEach((timeline) => timeline.kill());
    const place = (i: number) => {
      const [left, top] = corner(i);
      return `left:${left}px;top:${top}px;width:${PW}px;height:${PH}px`;
    };
    board.innerHTML =
      scenes.map((scene, i) => `<section class="s ${scene.id} ${scene.look ?? ""}" aria-label="${scene.name}" style="${place(i)}">${scene.html(land, PW, PH)}</section>`).join("") +
      Array.from({ length: columns * rows - scenes.length }, (_, k) => `<div class="s cap" aria-hidden="true" style="${place(scenes.length + k)}">${LOGO}</div>`).join("");
    sections = $$(".s", board);
    timelines = scenes.map((scene, i) => {
      const section = sections[i]!;
      scene.fit?.forEach(([selector, portrait, landscape]) => fit(section, selector, land ? landscape : portrait));
      const timeline = gsap.timeline({ paused: true });
      scene.enter(timeline, section, land, PW, PH);
      return timeline;
    });
    const [x, y] = center(current);
    Object.assign(view, { x, y, scale: 1, roll: 0, turn: 0 });
    draw();
    show((i) => i === current);
    mark(current);
    if (chosenArt) pickArt(chosenArt, false);
  };

  const arts = shareArts(data);
  function pickArt(i: number, animate = true) {
    chosenArt = i;
    const section = sections[last]!;
    const src = arts[i]!.src;
    const picture = $<HTMLImageElement>(".ph", section);
    picture.src = $<HTMLImageElement>(".bl", section).src = src;
    $$(".sw", section).forEach((button, j) => button.setAttribute("aria-pressed", String(i === j)));
    if (animate && !calm) gsap.fromTo(picture, { opacity: 0, scale: 1.14 }, { opacity: 1, scale: 1, duration: 0.6, ease: "power3.out" });
  }

  const openGallery = () => {
    gal.showModal();
    gal.scrollTop = 0;
    events.overlay(true);
    if (!calm) gsap.fromTo($$(".grid>div", gal), { rotationY: -95, y: 60, opacity: 0 }, { rotationY: 0, y: 0, opacity: 1, duration: 0.7, stagger: 0.06, ease: "back.out(1.3)", clearProps: "transform" });
  };
  gal.addEventListener("close", () => events.overlay(false), listen);
  $(".x", gal).addEventListener("click", () => gal.close(), listen);

  const messages = $(".toast", root);
  let messageTimer = 0;
  const toast = (text: string) => {
    messages.textContent = text;
    messages.classList.add("on");
    clearTimeout(messageTimer);
    messageTimer = window.setTimeout(() => messages.classList.remove("on"), 2800);
  };

  // Toque nos lados, arrasto, setas e os botões.
  let press: { x: number; control: boolean } | null = null;
  cam.addEventListener(
    "pointerdown",
    (e) => {
      if (e.button === 0) press = { x: e.clientX, control: Boolean((e.target as Element).closest("button,a,.ctl,.cr")) };
    },
    listen,
  );
  window.addEventListener(
    "pointermove",
    (e) => {
      if (e.pointerType === "mouse") {
        light.tx = (e.clientX / W) * 2 - 1;
        light.ty = (e.clientY / H) * 2 - 1;
        light.mouse = true;
      }
      if (!press || press.control || travel?.isActive()) return;
      const moved = e.clientX - press.x;
      if (Math.abs(moved) < 6) return;
      view.x = center(current)[0] - moved * 0.45;
      view.turn = (moved / W) * 7;
      draw();
    },
    listen,
  );
  window.addEventListener(
    "pointerup",
    (e) => {
      if (!press) return;
      const { x, control } = press;
      press = null;
      if (control) return;
      const moved = e.clientX - x;
      if (Math.abs(moved) > 44) go(wanted + (moved < 0 ? 1 : -1));
      else if (Math.abs(moved) > 6) go(current);
      else go(wanted + (e.clientX - root.getBoundingClientRect().left < W * 0.3 ? -1 : 1));
    },
    listen,
  );
  window.addEventListener(
    "pointercancel",
    () => {
      if (press) go(current);
      press = null;
    },
    listen,
  );
  board.addEventListener(
    "click",
    (e) => {
      const button = (e.target as Element).closest<HTMLElement>("button");
      if (!button) return;
      if (button.dataset.year) events.year(Number(button.dataset.year));
      else if (button.dataset.do === "gallery") openGallery();
      else if (button.dataset.do === "art") pickArt(Number(button.dataset.art));
      else if (button.dataset.do === "save") events.save(arts[chosenArt]!.src);
      else if (button.dataset.do === "share") events.share(arts[chosenArt]!.src);
      else if (button.dataset.do === "again") go(0);
    },
    listen,
  );
  marks.forEach((button, i) => button.addEventListener("click", () => go(i), listen));
  prev.addEventListener("click", () => go(wanted - 1), listen);
  next.addEventListener("click", () => go(wanted + 1), listen);
  $(".close", root).addEventListener("click", events.close, listen);
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.defaultPrevented) return;
      if (e.key === "Escape") {
        e.preventDefault();
        if (gal.open) gal.close();
        else events.close();
        return;
      }
      if (gal.open) return;
      const way = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
      // O alvo de verdade fica dentro do shadow DOM: espaço num botão aperta o botão.
      const onButton = (e.composedPath()[0] as Element | undefined)?.closest?.("button,a");
      if (way || (e.key === " " && !onButton)) {
        e.preventDefault();
        go(wanted + (way || 1));
      }
    },
    listen,
  );

  // A luz e a profundidade seguem o mouse. No toque, um balanço lento.
  const light = { tx: 0, ty: 0, x: 0, y: 0, mouse: false };
  const tick = (t: number, dt: number) => {
    if (!light.mouse) {
      light.tx = Math.sin(t * 0.55);
      light.ty = Math.cos(t * 0.42) * 0.7;
    }
    light.x += (light.tx - light.x) * 0.06;
    light.y += (light.ty - light.y) * 0.06;
    const style = sections[current]!.style;
    style.setProperty("--mx", light.x.toFixed(3));
    style.setProperty("--my", light.y.toFixed(3));
    step?.(t, Math.min(dt / 1000, 0.05));
  };

  let stopped = false;
  build();
  let resizeTimer = 0;
  const resized = new ResizeObserver(() => {
    clearTimeout(resizeTimer);
    resizeTimer = window.setTimeout(() => {
      if (root.clientWidth === W && root.clientHeight === H) return;
      build();
      timelines[current]!.progress(1);
    }, 160);
  });
  resized.observe(root);
  const ready = Promise.all([document.fonts?.ready, ...$$<HTMLImageElement>("img", sections[0]!).map((image) => image.decode?.().catch(() => undefined))]);
  void Promise.race([ready, new Promise((done) => setTimeout(done, 2500))]).then(() => {
    if (stopped) return;
    play(current);
    warm(1);
    if (!calm) gsap.ticker.add(tick);
  });

  return {
    toast,
    destroy: () => {
      stopped = true;
      off.abort();
      resized.disconnect();
      clearTimeout(resizeTimer);
      clearTimeout(messageTimer);
      gsap.ticker.remove(tick);
      rest();
      travel?.kill();
      gsap.killTweensOf(view);
      timelines.forEach((timeline) => timeline.kill());
      root.replaceChildren();
    },
  };
}
