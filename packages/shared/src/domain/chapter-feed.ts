// Novidades (M21): os capítulos que chegaram nas obras da biblioteca, agrupados por dia no fuso do computador.

import type { ChapterView } from "./online";

export type FeedState = "all" | "unread" | "read";

export interface FeedItem {
  seriesId: number;
  seriesTitle: string;
  seriesHasCover: boolean;
  sourceName: string | null;
  /** Quando o Prancha viu o capítulo pela primeira vez. */
  seenAt: number;
  chapter: ChapterView;
}

export interface FeedPage {
  items: FeedItem[];
  nextCursor: number | null;
}

export interface FeedDay {
  /** `2026-12-16`, no fuso local. */
  key: string;
  label: string;
  items: FeedItem[];
}

const pad = (n: number) => String(n).padStart(2, "0");
const dayKey = (at: number) => {
  const d = new Date(at);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
};

/** "Hoje", "Ontem" ou a data por extenso, sempre pelo dia do computador (meia-noite local, não UTC). */
export function dayLabel(at: number, now: number): string {
  const key = dayKey(at);
  if (key === dayKey(now)) return "Hoje";
  const yesterday = new Date(now);
  yesterday.setDate(yesterday.getDate() - 1);
  if (key === dayKey(yesterday.getTime())) return "Ontem";
  const sameYear = new Date(at).getFullYear() === new Date(now).getFullYear();
  return new Date(at).toLocaleDateString("pt-BR", sameYear ? { weekday: "long", day: "numeric", month: "long" } : { day: "numeric", month: "long", year: "numeric" });
}

/** Agrupa na ordem em que os itens chegaram (do mais recente ao mais antigo). */
export function groupByDay(items: readonly FeedItem[], now: number): FeedDay[] {
  const days: FeedDay[] = [];
  for (const item of items) {
    const key = dayKey(item.seenAt);
    const last = days.at(-1);
    if (last && last.key === key) last.items.push(item);
    else days.push({ key, label: dayLabel(item.seenAt, now), items: [item] });
  }
  return days;
}

/** O nome do capítulo como aparece na lista: número e título, sem repetir o número. */
export function chapterName(chapter: Pick<ChapterView, "number" | "title">): string {
  if (!chapter.number || chapter.title.includes(chapter.number)) return chapter.title;
  return `${chapter.number} · ${chapter.title}`;
}

export const FEED_EMPTY: Record<FeedState, string> = {
  all: "Nenhum capítulo novo",
  unread: "Nenhum capítulo novo para ler",
  read: "Nenhum capítulo novo lido",
};
