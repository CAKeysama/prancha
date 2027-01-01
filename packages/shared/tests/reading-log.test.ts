import { describe, expect, it } from "vitest";
import { IDLE_MS, ReadingClock, SPLIT_MS } from "@prancha/shared/domain/reading-log";

const START = new Date(2027, 0, 15, 20, 0, 0).getTime();
const at = (seconds: number) => START + seconds * 1000;

function setup() {
  let next = 0;
  const clock = new ReadingClock(() => `r${++next}`);
  clock.setChapters([
    { first: 0, count: 5, bookmark: { kind: "chapter", id: 1 } },
    { first: 5, count: 3, bookmark: { kind: "chapter", id: 2 } },
  ]);
  clock.setMode("single", START);
  return clock;
}

describe("histórico de leitura", () => {
  it("abrir e sair sem ler não entra", () => {
    const clock = setup();
    clock.view({ pages: [0], how: "restore" }, at(0));
    clock.activity(at(5));
    expect(clock.take(at(10))).toEqual([]);
  });

  it("conta tempo e páginas, e só devolve o que mudou", () => {
    const clock = setup();
    clock.view({ pages: [0], how: "restore" }, at(0));
    clock.view({ pages: [1], how: "step" }, at(20));
    clock.view({ pages: [0], how: "step" }, at(30));
    const [entry] = clock.take(at(40));
    expect(entry).toMatchObject({ uid: "r1", target: { kind: "chapter", id: 1 }, startedAt: at(0), endedAt: at(40), activeMs: 40_000, pages: 2, pageCount: 5, finished: false, mode: "single", utcOffset: -new Date(START).getTimezoneOffset() });
    expect(clock.take(at(40))).toEqual([]);
    clock.view({ pages: [1], how: "step" }, at(50));
    expect(clock.take(at(50))).toMatchObject([{ uid: "r1", activeMs: 50_000, pages: 2 }]);
  });

  it("parar de mexer para de contar, e a pausa não entra ao voltar", () => {
    const clock = setup();
    clock.view({ pages: [1], how: "step" }, at(0));
    expect(clock.take(at(15 * 60))).toMatchObject([{ activeMs: IDLE_MS }]);
    clock.activity(at(20 * 60));
    clock.view({ pages: [2], how: "step" }, at(20 * 60 + 10));
    expect(clock.take(at(20 * 60 + 10))).toMatchObject([{ uid: "r1", activeMs: IDLE_MS + 10_000 }]);
  });

  it("com a janela escondida, o tempo não anda", () => {
    const clock = setup();
    clock.view({ pages: [1], how: "step" }, at(0));
    clock.setVisible(false, at(10));
    expect(clock.take(at(60))).toMatchObject([{ activeMs: 10_000, endedAt: at(10) }]);
    clock.setVisible(true, at(100));
    expect(clock.take(at(105))).toMatchObject([{ uid: "r1", activeMs: 15_000 }]);
  });

  it("depois de uma pausa longa ou da meia-noite, é outra leitura", () => {
    const clock = setup();
    clock.view({ pages: [1], how: "step" }, at(0));
    clock.view({ pages: [2], how: "step" }, at(0) + IDLE_MS + SPLIT_MS);
    expect(clock.take(at(0) + IDLE_MS + SPLIT_MS).map((entry) => entry.uid)).toEqual(["r1", "r2"]);

    const night = setup();
    const late = new Date(2027, 0, 15, 23, 59, 50).getTime();
    night.view({ pages: [1], how: "step" }, late);
    night.view({ pages: [2], how: "step" }, late + 20_000);
    expect(night.take(late + 20_000)).toMatchObject([{ uid: "r1", activeMs: 20_000, pages: 1 }, { uid: "r2", startedAt: late + 20_000, pages: 1 }]);
  });

  it("virar até a última página termina; saltar para ela, não", () => {
    const clock = setup();
    clock.view({ pages: [4], how: "jump" }, at(0));
    expect(clock.take(at(1))).toMatchObject([{ finished: false }]);
    clock.pressedNextAtEnd(at(2));
    expect(clock.take(at(2))).toMatchObject([{ finished: true }]);

    const double = setup();
    double.view({ pages: [3, 4], how: "step" }, at(0));
    expect(double.take(at(0))).toMatchObject([{ finished: true, pages: 2 }]);
  });

  it("rolando, termina um capítulo e começa o outro, e cada um tem a sua leitura", () => {
    const clock = setup();
    clock.setMode("webtoon", at(0));
    clock.view({ pages: [0], how: "restore" }, at(0));
    clock.view({ pages: [3], how: "scroll", passed: 2 }, at(30));
    expect(clock.take(at(30))).toMatchObject([{ pages: 4, finished: false }]);
    clock.view({ pages: [5], how: "scroll", passed: 4 }, at(60));
    clock.view({ pages: [6], how: "scroll", passed: 5 }, at(70));
    expect(clock.take(at(70))).toMatchObject([
      { target: { id: 1 }, finished: true, activeMs: 60_000, mode: "webtoon" },
      { target: { id: 2 }, finished: false, activeMs: 10_000, pages: 2, pageCount: 3 },
    ]);
  });

  it("voltar ao capítulo anterior continua a mesma leitura", () => {
    const clock = setup();
    clock.view({ pages: [4], how: "step" }, at(0));
    clock.view({ pages: [5], how: "step" }, at(10));
    clock.view({ pages: [4], how: "step" }, at(20));
    expect(clock.take(at(25))).toMatchObject([{ uid: "r1", activeMs: 15_000 }, { uid: "r2", activeMs: 10_000 }]);
  });

  it("vale o modo em que se leu por mais tempo", () => {
    const clock = setup();
    clock.view({ pages: [1], how: "step" }, at(0));
    clock.setMode("guided", at(10));
    clock.activity(at(60));
    clock.setMode("double", at(70));
    expect(clock.take(at(75))).toMatchObject([{ mode: "guided" }]);
  });

  it("o relógio do aparelho voltando no tempo não gera tempo negativo", () => {
    const clock = setup();
    clock.view({ pages: [1], how: "step" }, at(3600));
    clock.view({ pages: [2], how: "step" }, at(0));
    const [entry] = clock.take(at(10));
    expect(entry!.activeMs).toBeGreaterThanOrEqual(0);
    expect(entry!.endedAt).toBeGreaterThanOrEqual(entry!.startedAt);
  });
});
