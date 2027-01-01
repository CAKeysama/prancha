import { useEffect, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { ReadingClock, type LogChapter, type LogMode } from "@prancha/shared/domain/reading-log";
import { api } from "@prancha/shared/services/api";
import { cancellable } from "@prancha/shared/services/events";

/** De quanto em quanto tempo a leitura em andamento é gravada: uma queda perde no máximo isto. */
const SAVE_MS = 30_000;
/** Rolar gera muitos eventos por segundo, e um basta. */
const ACTIVITY_MS = 1000;
const ACTIVITY_EVENTS = ["pointerdown", "keydown", "wheel", "touchmove", "scroll"] as const;

/** Mede a leitura e guarda no histórico deste aparelho (Recap). Vale para capítulos das fontes e para HQs da biblioteca. */
export function useReadingLog(chapters: LogChapter[], mode: LogMode): ReadingClock {
  const [clock] = useState(() => new ReadingClock());

  useEffect(() => clock.setChapters(chapters), [clock, chapters]);
  useEffect(() => clock.setMode(mode, Date.now()), [clock, mode]);

  useEffect(() => {
    // O histórico nunca atrapalha a leitura: uma gravação que falha (a obra saiu do banco, por exemplo) é deixada para lá.
    const save = () => Promise.all(clock.take(Date.now()).map((entry) => api.readingLogRecord(entry).catch(() => undefined)));
    let last = 0;
    const onActivity = () => {
      const now = Date.now();
      if (now - last < ACTIVITY_MS && now >= last) return;
      last = now;
      clock.activity(now);
    };
    const onVisibility = () => {
      const visible = document.visibilityState !== "hidden";
      clock.setVisible(visible, Date.now());
      if (!visible) void save();
    };
    const onUnload = () => void save();
    for (const name of ACTIVITY_EVENTS) window.addEventListener(name, onActivity, { capture: true, passive: true });
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("beforeunload", onUnload);
    const timer = window.setInterval(() => void save(), SAVE_MS);
    const offClose = cancellable(() =>
      getCurrentWindow().onCloseRequested(async () => {
        // Nunca impedir o fechamento por muito tempo.
        await Promise.race([save(), new Promise((done) => window.setTimeout(done, 800))]);
      }),
    );
    return () => {
      for (const name of ACTIVITY_EVENTS) window.removeEventListener(name, onActivity, { capture: true });
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("beforeunload", onUnload);
      window.clearInterval(timer);
      offClose();
      void save();
    };
  }, [clock]);

  return clock;
}
