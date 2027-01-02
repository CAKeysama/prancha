// Dezembro e janeiro: o Início chama para o Recap do ano até a pessoa abrir.
import { useEffect, useState } from "react";
import { defaultRecapYear, isRecapSeason, recapYears } from "@prancha/shared/domain/recap";
import { api } from "@prancha/shared/services/api";

const KEY = "prancha.recap.visto";

export function markRecapSeen(year: number) {
  try {
    localStorage.setItem(KEY, String(year));
  } catch {
    /* sem armazenamento, o convite só volta a aparecer */
  }
}

function seen(year: number): boolean {
  try {
    return Number(localStorage.getItem(KEY)) >= year;
  } catch {
    return false;
  }
}

/** O ano do convite, ou `null` quando não é época, não há o que mostrar ou a pessoa já viu. */
export function useRecapInvite(): number | null {
  const [year, setYear] = useState<number | null>(null);
  useEffect(() => {
    const now = Date.now();
    if (!isRecapSeason(now)) return;
    let live = true;
    api
      .recapHistory(false)
      .then((history) => {
        const found = history && defaultRecapYear(recapYears(history), now);
        if (live && found && !seen(found)) setYear(found);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, []);
  return year;
}
