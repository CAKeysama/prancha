// Pesquisa da biblioteca com campos: `autor:kenji`, `tag:"slice of life"`, `-palavra`, `estado:lendo`.
// Escrito para o Prancha (M09); não é uma adaptação do analisador do Mihon.

import { foldText } from "./library-items";
import type { FieldTerm, ReadStatus, SearchField } from "./types";

export interface ParsedSearch {
  /** Cada termo precisa aparecer (frases entre aspas chegam inteiras). */
  words: string[];
  excludedWords: string[];
  fields: FieldTerm[];
  /** `estado:` vira filtro de estado, somado aos chips. */
  statuses: ReadStatus[];
  excludeStatuses: ReadStatus[];
}

/** Nomes aceitos para cada campo, já sem acento e em minúsculas. */
const FIELD_NAMES: Record<string, SearchField | "status"> = {
  autor: "writer",
  autora: "writer",
  author: "writer",
  roteiro: "writer",
  serie: "series",
  series: "series",
  editora: "publisher",
  publisher: "publisher",
  tag: "tag",
  tags: "tag",
  genero: "tag",
  estado: "status",
  status: "status",
};

/** Valores aceitos em `estado:`; hífen, espaço e acento não importam. */
const STATUS_NAMES: Record<string, ReadStatus> = {
  naolido: "unread",
  naolida: "unread",
  naolidos: "unread",
  naolidas: "unread",
  novo: "unread",
  novos: "unread",
  unread: "unread",
  lendo: "reading",
  andamento: "reading",
  emandamento: "reading",
  comecado: "reading",
  reading: "reading",
  lido: "completed",
  lida: "completed",
  lidos: "completed",
  lidas: "completed",
  concluido: "completed",
  concluida: "completed",
  completed: "completed",
};

interface Token {
  exclude: boolean;
  field: string | null;
  value: string;
}

/** Separa por espaços, respeitando aspas. Aspa sem par vai até o fim. */
function tokenize(text: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  while (i < text.length) {
    while (i < text.length && /\s/.test(text.charAt(i))) i++;
    if (i >= text.length) break;
    let exclude = false;
    if (text.charAt(i) === "-" && i + 1 < text.length && !/\s/.test(text.charAt(i + 1))) {
      exclude = true;
      i++;
    }
    let field: string | null = null;
    const name = /^([\p{L}]+):/u.exec(text.slice(i));
    if (name) {
      field = name[1] ?? null;
      i += name[0].length;
    }
    let value: string;
    if (text.charAt(i) === '"') {
      const close = text.indexOf('"', i + 1);
      const end = close === -1 ? text.length : close;
      value = text.slice(i + 1, end);
      i = close === -1 ? text.length : close + 1;
    } else {
      const from = i;
      while (i < text.length && !/\s/.test(text.charAt(i))) i++;
      value = text.slice(from, i);
    }
    tokens.push({ exclude, field, value: value.trim() });
  }
  return tokens;
}

export function parseLibrarySearch(text: string): ParsedSearch {
  const out: ParsedSearch = { words: [], excludedWords: [], fields: [], statuses: [], excludeStatuses: [] };
  const addWord = (word: string, exclude: boolean) => {
    if (!word) return;
    (exclude ? out.excludedWords : out.words).push(word);
  };
  for (const token of tokenize(text)) {
    // Campo desconhecido ou valor que não é estado: vira texto livre, como foi digitado (sem aspas).
    const asText = () => addWord(`${token.field}:${token.value}`, token.exclude);
    const field = token.field === null ? undefined : FIELD_NAMES[foldText(token.field)];
    if (token.field !== null && field === undefined) {
      asText();
      continue;
    }
    if (field === "status") {
      const status = STATUS_NAMES[foldText(token.value).replace(/[\s-]/g, "")];
      if (status) {
        const list = token.exclude ? out.excludeStatuses : out.statuses;
        if (!list.includes(status)) list.push(status);
      } else if (token.value) {
        asText();
      }
      continue;
    }
    if (field) {
      if (token.value) out.fields.push({ field, value: token.value, exclude: token.exclude });
      continue;
    }
    addWord(token.value, token.exclude);
  }
  return out;
}
