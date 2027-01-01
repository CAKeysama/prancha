// O que entra no histórico de leitura, para o Recap do ano: tempo lendo, páginas vistas, modo e se chegou ao fim.
// Regras puras, com o instante sempre dado por quem chama (packages/shared/tests/reading-log.test.ts).
// Quem grava é crates/prancha-core/src/reading_log.rs; com a conta, as leituras de todos os aparelhos se juntam.

import { targetKey, type BookmarkTarget } from "./bookmarks";
import type { View } from "./reading-lifecycle";
import type { ReaderMode } from "./settings";

export type LogMode = ReaderMode | "guided";

export interface ReadingLogEntry {
  uid: string;
  target: BookmarkTarget;
  startedAt: number;
  endedAt: number;
  /** Tempo lendo, sem as pausas e sem a janela escondida. */
  activeMs: number;
  /** Páginas diferentes que passaram pela tela. */
  pages: number;
  pageCount: number;
  finished: boolean;
  mode: LogMode;
  /** Minutos do fuso em relação ao UTC (-180 em Brasília), para saber o dia e a hora de quem leu. */
  utcOffset: number;
}

export interface LogChapter {
  first: number;
  count: number;
  bookmark?: BookmarkTarget | null;
}

/** Sem mexer no leitor por mais que isto, o resto não conta: a pessoa saiu de perto. */
export const IDLE_MS = 3 * 60_000;
/** Depois de uma pausa assim, continuar é outra leitura. */
export const SPLIT_MS = 30 * 60_000;

interface Reading {
  uid: string;
  target: BookmarkTarget;
  startedAt: number;
  endedAt: number;
  activeMs: number;
  seen: Set<number>;
  pageCount: number;
  finished: boolean;
  modes: Map<LogMode, number>;
  mode: LogMode;
  /** A leitura andou: abrir por engano e sair não entra no histórico. */
  moved: boolean;
}

const day = (at: number) => new Date(at).toDateString();

export class ReadingClock {
  private chapters: LogChapter[] = [];
  private readonly readings = new Map<string, Reading>();
  private readonly unsaved = new Set<Reading>();
  private current: Reading | null = null;
  private currentChapter: LogChapter | null = null;
  private lastPage = 0;
  private activeAt = 0;
  private countedUntil = 0;
  private visible = true;
  private mode: LogMode = "single";

  constructor(private readonly uid: () => string = () => crypto.randomUUID()) {}

  setChapters(chapters: LogChapter[]) {
    this.chapters = chapters;
  }

  setMode(mode: LogMode, now: number) {
    this.settle(now);
    this.mode = mode;
  }

  /** Conta o tempo até agora, ou até a pessoa ter parado de mexer. */
  private settle(now: number) {
    const reading = this.current;
    if (!reading || !this.visible) return;
    const until = Math.min(now, this.activeAt + IDLE_MS);
    const passed = until - this.countedUntil;
    if (passed <= 0) return;
    this.countedUntil = until;
    reading.activeMs += passed;
    reading.endedAt = until;
    reading.modes.set(this.mode, (reading.modes.get(this.mode) ?? 0) + passed);
    if ((reading.modes.get(this.mode) ?? 0) >= (reading.modes.get(reading.mode) ?? 0)) reading.mode = this.mode;
    this.unsaved.add(reading);
  }

  private resume(now: number) {
    this.activeAt = now;
    this.countedUntil = now;
  }

  /** A leitura deste capítulo neste leitor. Depois de uma pausa longa, ou da meia-noite, começa outra. */
  private open(chapter: LogChapter, target: BookmarkTarget, now: number): Reading {
    const key = targetKey(target);
    const known = this.readings.get(key);
    if (known && now >= known.startedAt && now - known.endedAt < SPLIT_MS && day(known.startedAt) === day(now)) return known;
    const reading: Reading = { uid: this.uid(), target, startedAt: now, endedAt: now, activeMs: 0, seen: new Set(), pageCount: chapter.count, finished: false, modes: new Map(), mode: this.mode, moved: false };
    this.readings.set(key, reading);
    return reading;
  }

  /** A pessoa mexeu no leitor: rolou, tocou, apertou uma tecla. */
  activity(now: number) {
    this.settle(now);
    this.resume(now);
    if (this.current && this.currentChapter) this.current = this.open(this.currentChapter, this.current.target, now);
  }

  /** O que está na tela mudou. */
  view(view: View, now: number) {
    const first = view.pages[0];
    if (first === undefined) return;
    this.settle(now);
    // Rolando, o fim de um capítulo costuma passar junto com o começo do seguinte.
    if (view.how === "scroll" && view.passed !== undefined) this.passed(view.passed);

    const chapter = this.chapters.findLast((item) => item.first <= first);
    if (!chapter?.bookmark) {
      this.current = null;
      this.currentChapter = null;
      return;
    }
    const same = this.currentChapter?.first === chapter.first;
    const from = this.lastPage;
    this.lastPage = first;
    this.resume(now);
    const reading = this.open(chapter, chapter.bookmark, now);
    this.current = reading;
    this.currentChapter = chapter;
    reading.pageCount = chapter.count;
    for (const page of view.pages) reading.seen.add(page - chapter.first);
    // Uma rolagem longa passa por páginas curtas sem parar em nenhuma.
    if (view.how === "scroll" && same) for (let page = Math.min(from, first); page <= Math.max(from, first); page++) reading.seen.add(page - chapter.first);
    if (view.how !== "restore") reading.moved = true;
    if (view.how === "step" && view.passed === undefined && view.pages.includes(chapter.first + chapter.count - 1)) reading.finished = true;
    this.unsaved.add(reading);
  }

  private passed(page: number) {
    const { current, currentChapter: chapter } = this;
    if (!current || !chapter || page < chapter.first + chapter.count - 1) return;
    current.moved = true;
    current.finished = true;
    this.unsaved.add(current);
  }

  /** "Próxima" na última página: não muda a tela, mas é chegar ao fim. */
  pressedNextAtEnd(now: number) {
    this.activity(now);
    if (this.currentChapter) this.passed(this.currentChapter.first + this.currentChapter.count - 1);
  }

  /** Janela escondida, app em segundo plano ou de volta. */
  setVisible(visible: boolean, now: number) {
    if (visible === this.visible) return;
    this.settle(now);
    this.visible = visible;
    if (!visible) return;
    this.resume(now);
    this.activity(now);
  }

  /** O que mudou desde a última gravação. */
  take(now: number): ReadingLogEntry[] {
    this.settle(now);
    const utcOffset = -new Date(now).getTimezoneOffset();
    const ready = [...this.unsaved].filter((reading) => reading.moved);
    return ready.map((reading) => {
      this.unsaved.delete(reading);
      const { uid, target, startedAt, endedAt, activeMs, seen, pageCount, finished, mode } = reading;
      return { uid, target, startedAt, endedAt, activeMs, pages: seen.size, pageCount, finished, mode, utcOffset };
    });
  }
}
