// Seleção múltipla na biblioteca (M26): Ctrl+clique, Shift+clique, Ctrl+A e Esc, como no Explorador de Arquivos.

import { isSeries, itemKey, type LibraryItem } from "./library-items";

export interface BatchSelection {
  comics: number[];
  series: number[];
}

export type BatchAction =
  | { kind: "favorite"; value: boolean }
  | { kind: "read"; value: boolean }
  | { kind: "addToCollection"; collectionId: number }
  | { kind: "remove" }
  | { kind: "download" };

export interface BatchOutcome {
  comics: number;
  series: number;
  downloads: number;
}

/** Liga ou desliga um item. */
export function toggled(selected: ReadonlySet<string>, key: string): Set<string> {
  const next = new Set(selected);
  if (next.has(key)) next.delete(key);
  else next.add(key);
  return next;
}

/**
 * Do item de referência até o clicado, na ordem da lista que está na tela (só o que passou pela pesquisa e pelos
 * filtros). Sem referência visível, só o clicado.
 */
export function rangeKeys(visible: readonly string[], anchor: string | null, target: string): string[] {
  const to = visible.indexOf(target);
  if (to < 0) return [];
  const from = anchor === null ? -1 : visible.indexOf(anchor);
  if (from < 0) return [target];
  const [start, end] = from <= to ? [from, to] : [to, from];
  return visible.slice(start, end + 1);
}

/** Fica só o que ainda está na tela: um filtro novo não deixa itens escondidos selecionados. */
export function visibleOnly(selected: ReadonlySet<string>, visible: readonly string[]): Set<string> {
  const keep = new Set(visible);
  return new Set([...selected].filter((key) => keep.has(key)));
}

export function selectionOf(items: readonly LibraryItem[], selected: ReadonlySet<string>): BatchSelection {
  const out: BatchSelection = { comics: [], series: [] };
  for (const item of items) {
    if (!selected.has(itemKey(item))) continue;
    (isSeries(item) ? out.series : out.comics).push(item.id);
  }
  return out;
}

export const selectedLabel = (n: number) => `${n} ${n === 1 ? "item selecionado" : "itens selecionados"}`;

/** "1 item marcado", "3 itens marcados". */
const items = (n: number, participle = "") => {
  const noun = n === 1 ? "item" : "itens";
  return participle ? `${n} ${noun} ${n === 1 ? participle : `${participle}s`}` : `${n} ${noun}`;
};

/** A mensagem depois de uma ação em lote. */
export function batchDoneLabel(action: BatchAction, outcome: BatchOutcome): string {
  const n = outcome.comics + outcome.series;
  switch (action.kind) {
    case "favorite":
      return action.value ? `${items(n)} nos favoritos` : `${items(n)} fora dos favoritos`;
    case "read":
      return `${items(n, "marcado")} como ${action.value ? "concluído" : "não lido"}${n === 1 ? "" : "s"}`;
    case "addToCollection":
      return `${items(n)} na coleção`;
    case "remove":
      return `${items(n, "removido")} da biblioteca`;
    case "download":
      return outcome.downloads === 0 ? "Nenhum capítulo novo para baixar" : `${outcome.downloads} ${outcome.downloads === 1 ? "capítulo na fila" : "capítulos na fila"}`;
  }
}
