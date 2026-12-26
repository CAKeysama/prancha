import { useId, useRef } from "react";
import { EyeOff, Info, MoreHorizontal, Sparkles } from "lucide-react";
import { IconButton } from "../../components/Button";
import { EmptyState, ErrorState, Spinner } from "../../components/Feedback";
import { Menu, type MenuEntry } from "../../components/Menu";
import { PageHeader } from "../../components/PageHeader";
import { useToast } from "../../components/Toast";
import { cn } from "../../components/cn";
import { THUMB_WIDTHS } from "@prancha/shared/domain/settings";
import type { Suggestion } from "@prancha/shared/domain/online";
import { api, errorMessage } from "@prancha/shared/services/api";
import { useLibraryData } from "../../app/library-events";
import { useNav } from "../../app/navigation";
import { useCompact } from "../../app/platform";
import { useScrollMemory } from "../../app/scroll-memory";
import { useSettings } from "../../app/settings-context";
import { OnlineCover, SERIES_GRID } from "../online/parts";

/** Quantas obras a prateleira do Início mostra, como as outras. O resto fica em "Ver tudo". */
const SHELF = 12;
const NONE: Suggestion[] = [];

function useSuggestionsData() {
  const { settings } = useSettings();
  const online = settings["plugins.online"];
  const result = useLibraryData(() => (online ? api.seriesSuggestions() : Promise.resolve(NONE)), [online], "series-suggestions");
  return { ...result, data: online ? result.data : NONE };
}

/** As recomendações do dia. Uma falha aqui não atrapalha o Início: a prateleira só não aparece. */
export function useSuggestions(): Suggestion[] {
  return useSuggestionsData().data ?? NONE;
}

/** Só a capa e o título. O motivo e o "Não me interessa" ficam nas ações: o botão no PC, o toque longo no celular. */
function SuggestionCard({ suggestion: { series, because }, width }: { suggestion: Suggestion; width?: number }) {
  const nav = useNav();
  const toast = useToast();
  const phone = useCompact();
  const titleId = useId();
  const menuButton = useRef<HTMLButtonElement | null>(null);
  const open = () => nav.navigate({ name: "series", id: series.id });
  const dismiss = async (dismissed: boolean) => {
    try {
      await api.seriesSuggestionDismiss(series.id, dismissed);
      if (dismissed) toast.show({ tone: "info", title: "Não será mais recomendada", message: series.title, action: { label: "Desfazer", onClick: () => void dismiss(false) } });
    } catch (e) {
      toast.error("Não foi possível alterar as recomendações", errorMessage(e));
    }
  };
  const items: MenuEntry[] = [
    { label: "Ver detalhes", icon: Info, onSelect: open },
    { label: "Não me interessa", icon: EyeOff, onSelect: () => void dismiss(true) },
  ];
  return (
    <article
      aria-labelledby={titleId}
      data-series-id={series.id}
      className="group relative"
      style={width ? { width } : undefined}
      onContextMenu={(e) => {
        e.preventDefault();
        menuButton.current?.click();
      }}
    >
      <button type="button" onClick={open} aria-label={`Ver detalhes de ${series.title}`} className="block w-full rounded-md text-left">
        <OnlineCover series={series} />
      </button>
      <div className="mt-2 flex items-start gap-1">
        <h3 id={titleId} className="line-clamp-2 min-w-0 flex-1 text-sm leading-5 font-semibold break-words" title={series.title}>
          {series.title}
        </h3>
        <div className={cn("-mr-1 shrink-0", phone && "hidden")}>
          <Menu
            label={`Porque você lê ${because}`}
            showLabel
            items={items}
            trigger={(p) => (
              <IconButton
                {...p}
                ref={(el) => {
                  p.ref(el);
                  menuButton.current = el;
                }}
                icon={MoreHorizontal}
                label={`Mais ações para ${series.title}`}
                size="sm"
              />
            )}
          />
        </div>
      </div>
    </article>
  );
}

/** A faixa do Início, com o mesmo tamanho de cartão das outras. */
export function SuggestionShelf({ items }: { items: Suggestion[] }) {
  const { settings } = useSettings();
  const phone = useCompact();
  const width = phone ? 116 : THUMB_WIDTHS[settings["appearance.thumbSize"]];
  return (
    <div role="list" className="-mx-1 flex gap-5 overflow-x-auto px-1 pt-1 pb-3 max-desk:-mx-4 max-desk:gap-3 max-desk:px-4 max-desk:[scrollbar-width:none]">
      {items.slice(0, SHELF).map((item) => (
        <div role="listitem" key={item.series.id} className="shrink-0">
          <SuggestionCard suggestion={item} width={width} />
        </div>
      ))}
    </div>
  );
}

/** "Ver tudo": os recomendados do dia inteiros. */
export function SuggestionsScreen() {
  const nav = useNav();
  const phone = useCompact();
  const { data, error } = useSuggestionsData();
  const scrollRef = useScrollMemory<HTMLDivElement>("suggestions");
  return (
    <div ref={scrollRef} className="h-full overflow-y-auto">
      <PageHeader title="Recomendados" onBack={phone ? undefined : nav.back} />
      <div className="px-6 py-6 max-desk:px-4 max-desk:py-4">
        {error && !data && <ErrorState title="Não foi possível carregar os recomendados" message={error} />}
        {!data && !error && <Spinner label="Carregando…" />}
        {data?.length === 0 && <EmptyState icon={Sparkles} title="Nada para recomendar agora" />}
        {data && data.length > 0 && (
          <ul className={SERIES_GRID}>
            {data.map((item) => (
              <li key={item.series.id}>
                <SuggestionCard suggestion={item} />
              </li>
            ))}
          </ul>
        )}
      </div>
    </div>
  );
}
