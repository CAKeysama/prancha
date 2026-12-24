import { Fragment, type ReactNode } from "react";
import { BookOpen, Calendar, Check, Clock, Eye, Flame, Heart, MessageCircle, Star, ThumbsUp, type LucideIcon } from "lucide-react";

// Texto que vem das fontes (sinopse, nome do capítulo, título): alguns sites escrevem estatísticas com emoji, como
// "👁 12 mil". A interface do Prancha não usa emoji ("não use emojis nunca na interface"): os conhecidos viram o
// ícone do app que diz a mesma coisa, e os outros saem do texto.

/** Emoji que tem um ícone equivalente. A chave é o primeiro símbolo, sem seletor de variação nem tom de pele. */
const ICONS: Record<string, { icon: LucideIcon; label: string }> = {
  "👁": { icon: Eye, label: "Visualizações" },
  "👀": { icon: Eye, label: "Visualizações" },
  "⭐": { icon: Star, label: "Nota" },
  "🌟": { icon: Star, label: "Nota" },
  "❤": { icon: Heart, label: "Curtidas" },
  "💖": { icon: Heart, label: "Curtidas" },
  "💗": { icon: Heart, label: "Curtidas" },
  "♥": { icon: Heart, label: "Curtidas" },
  "👍": { icon: ThumbsUp, label: "Curtidas" },
  "🔥": { icon: Flame, label: "Em alta" },
  "💬": { icon: MessageCircle, label: "Comentários" },
  "📅": { icon: Calendar, label: "Data" },
  "🗓": { icon: Calendar, label: "Data" },
  "🕒": { icon: Clock, label: "Hora" },
  "⏰": { icon: Clock, label: "Hora" },
  "📖": { icon: BookOpen, label: "Capítulos" },
  "📚": { icon: BookOpen, label: "Capítulos" },
  "✅": { icon: Check, label: "Concluído" },
  "✔": { icon: Check, label: "Concluído" },
};

/**
 * Um emoji, com o que vier grudado nele: seletor de variação, tom de pele, junções (ZWJ) e as bandeiras (pares de
 * letras regionais). Fica de fora o que também é texto comum, como ©, ® e ™.
 */
const MODIFIERS = String.raw`(?:\u{FE0F}|\p{Emoji_Modifier})*`;
const BASE = String.raw`[\u{1F000}-\u{1FAFF}\u{2300}-\u{23FF}\u{2600}-\u{27BF}\u{2B00}-\u{2BFF}]`;
const EMOJI = new RegExp(String.raw`[\u{1F1E6}-\u{1F1FF}]{2}|${BASE}${MODIFIERS}(?:\u{200D}${BASE}${MODIFIERS})*`, "gu");

const hasEmoji = (text: string) => {
  EMOJI.lastIndex = 0;
  const found = EMOJI.test(text);
  // O matchAll copia o lastIndex da expressão: ele precisa voltar ao começo.
  EMOJI.lastIndex = 0;
  return found;
};

/** O texto com os emoji conhecidos trocados por ícones e os outros removidos. */
export function SourceText({ children }: { children: string | null | undefined }): ReactNode {
  if (!children) return null;
  if (!hasEmoji(children)) return children;
  const parts: ReactNode[] = [];
  let last = 0;
  for (const match of children.matchAll(EMOJI)) {
    const at = match.index;
    if (at > last) parts.push(<Fragment key={parts.length}>{children.slice(last, at)}</Fragment>);
    // O ícone vem do primeiro símbolo: "👍🏽" é um joinha, "👁️" é o olho.
    const known = ICONS[String.fromCodePoint(match[0].codePointAt(0)!)];
    if (known) {
      const Icon = known.icon;
      parts.push(
        <span key={parts.length} className="mr-0.5 inline-flex align-[-0.125em]" role="img" aria-label={known.label}>
          <Icon size="1em" aria-hidden />
        </span>,
      );
    }
    last = at + match[0].length;
  }
  if (last < children.length) parts.push(<Fragment key={parts.length}>{children.slice(last)}</Fragment>);
  return <>{parts}</>;
}
