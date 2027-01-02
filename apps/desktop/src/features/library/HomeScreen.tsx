import { useMemo, type ReactNode } from "react";
import { BookOpen, ChevronRight, FolderPlus, Library, Plus } from "lucide-react";
import { Button, IconButton } from "../../components/Button";
import { HintText, useHint } from "../../components/Hint";
import { useCompact } from "../../app/platform";
import { ErrorState, ProgressBar, Spinner } from "../../components/Feedback";
import { PageHeader } from "../../components/PageHeader";
import { Cover } from "../../components/Cover";
import { homeItems, isSeries, seriesProgressLabel, seriesRatio, type LibraryItem } from "@prancha/shared/domain/library-items";
import { progressLabel, progressRatio, subtitle } from "@prancha/shared/domain/progress";
import { api } from "@prancha/shared/services/api";
import { useLibraryData } from "../../app/library-events";
import { useNav, type Route } from "../../app/navigation";
import { ADD_COMICS_HINT } from "../../app/config";
import { useScrollMemory } from "../../app/scroll-memory";
import { AddComicsButtons } from "./AddComicsButtons";
import { ComicShelf } from "./ComicCollectionView";
import { useImport } from "./import-context";
import { useComicActions } from "./comic-actions";
import { useLibrarySeries } from "./use-library-series";
import { SuggestionShelf, useSuggestions } from "./Suggestions";
import { OnlineCover } from "../online/parts";
import { useRecapInvite } from "../recap/season";
import recapArt from "../recap/art/capa-m.webp";

function Section({ title, to, children }: { title: string; to?: Route; children: ReactNode }) {
  const nav = useNav();
  const phone = useCompact();
  return (
    <section aria-label={title} className="mb-8 max-desk:mb-6">
      <div className="mb-3 flex items-center justify-between max-desk:mb-2">
        <h2 className="text-lg font-semibold">{title}</h2>
        {to &&
          (phone ? (
            // No celular só a seta: o título ao lado já diz o que ela abre.
            <IconButton icon={ChevronRight} label={`Ver tudo: ${title}`} onClick={() => nav.navigate(to)} className="-mr-2" />
          ) : (
            <Button variant="ghost" size="sm" trailingIcon={ChevronRight} onClick={() => nav.navigate(to)}>
              Ver tudo
            </Button>
          ))}
      </div>
      {children}
    </section>
  );
}

/** Destaque para retomar a leitura mais recente com um clique. */
function ResumeHero({ item }: { item: LibraryItem }) {
  const actions = useComicActions();
  const online = isSeries(item);
  const ratio = online ? seriesRatio(item) : progressRatio(item);
  const sub = online ? item.sourceName : subtitle(item);
  const phone = useCompact();
  const open = () => (online ? actions.openSeries(item) : actions.openDetails(item));
  const read = () => (online ? actions.readSeries(item) : actions.read(item));
  if (phone) {
    // No celular, só a obra e o botão de continuar: tocar na capa ou no título abre a obra (o "Detalhes" de antes), e
    // o título da seção não precisa ser dito, o cartão no topo já é o "continue de onde parou".
    return (
      <div className="mb-6 flex items-center gap-3 rounded-lg border border-border bg-surface p-3">
        <button type="button" onClick={open} aria-label={`Abrir ${item.title}`} className="flex min-w-0 flex-1 items-center gap-3 text-left">
          <span className="block w-16 shrink-0">
            {online ? <OnlineCover series={item} eager /> : <Cover comicId={item.id} title={item.title} kind={item.coverKind} rev={item.coverRev} error={item.coverError} eager />}
          </span>
          <span className="min-w-0 flex-1">
            <span className="block truncate text-lg font-semibold">{item.title}</span>
            {sub && <span className="block truncate text-sm text-muted">{sub}</span>}
            <span className="mt-1.5 block text-sm">{online ? seriesProgressLabel(item) : progressLabel(item)}</span>
            {ratio !== null && <ProgressBar value={ratio} label={`Progresso de ${item.title}`} className="mt-1.5" />}
          </span>
        </button>
        <Button phoneIconOnly variant="primary" icon={BookOpen} onClick={read} disabled={!online && item.missing}>
          Continuar leitura
        </Button>
      </div>
    );
  }
  return (
    <div className="mb-8 flex items-center gap-5 rounded-lg border border-border bg-surface p-4 max-desk:mb-6 max-desk:flex-wrap max-desk:gap-x-4 max-desk:gap-y-3 max-desk:p-3">
      <div className="w-20 shrink-0">
        {online ? <OnlineCover series={item} eager /> : <Cover comicId={item.id} title={item.title} kind={item.coverKind} rev={item.coverRev} error={item.coverError} eager />}
      </div>
      <div className="min-w-0 flex-1">
        <p className="text-xs font-medium tracking-wide text-muted uppercase">Continue de onde parou</p>
        <p className="mt-0.5 truncate text-xl font-semibold">{item.title}</p>
        {sub && <p className="truncate text-sm text-muted">{sub}</p>}
        <p className="mt-2 text-sm">{online ? seriesProgressLabel(item) : progressLabel(item)}</p>
        {ratio !== null && <ProgressBar value={ratio} label={`Progresso de ${item.title}`} className="mt-1.5 max-w-sm" />}
      </div>
      <div className="flex shrink-0 flex-col gap-2 sm:flex-row">
        <Button variant="ghost" onClick={open}>
          Detalhes
        </Button>
        <Button variant="primary" icon={BookOpen} onClick={read} disabled={!online && item.missing}>
          Continuar leitura
        </Button>
      </div>
    </div>
  );
}

/** Em dezembro e janeiro, até a pessoa abrir o Recap. */
function RecapInvite({ year }: { year: number }) {
  const nav = useNav();
  return (
    <button
      type="button"
      onClick={() => nav.navigate({ name: "recap" })}
      className="relative mb-6 flex h-24 w-full items-center overflow-hidden rounded-lg bg-[#241b3d] px-5 text-left text-white"
    >
      <img src={recapArt} alt="" className="absolute inset-y-0 right-0 h-full w-3/5 max-w-72 [mask-image:linear-gradient(90deg,transparent,#000_45%)] object-cover object-[50%_48%]" />
      <span className="relative text-xl font-bold">Seu Recap {year}</span>
      <ChevronRight size={20} className="relative ml-1" aria-hidden />
    </button>
  );
}

function EmptyHome() {
  const { pickAndImport } = useImport();
  const info = useHint("Como adicionar quadrinhos", true);
  return (
    <div className="mx-auto flex max-w-xl flex-col items-center px-6 py-14 text-center">
      <Library size={32} className="mb-4 text-accent" aria-hidden />
      <h2 className="text-2xl font-semibold">
        Sua biblioteca está vazia
        {info.toggle}
      </h2>
      <HintText hint={info} className="mt-2 text-base text-muted">
        {ADD_COMICS_HINT}
      </HintText>
      <div className="mt-6 flex flex-wrap justify-center gap-2">
        <Button phoneIconOnly variant="primary" icon={Plus} onClick={() => void pickAndImport("files")}>
          Adicionar quadrinhos
        </Button>
        <Button phoneIconOnly icon={FolderPlus} onClick={() => void pickAndImport("folder")}>
          Adicionar pasta
        </Button>
      </div>
    </div>
  );
}

export function HomeScreen() {
  const { data: home, error, reload } = useLibraryData(() => api.home(), [], "home");
  const series = useLibrarySeries();
  const suggestions = useSuggestions();
  const recapYear = useRecapInvite();
  const data = useMemo(() => home && homeItems(home, series), [home, series]);
  const scrollRef = useScrollMemory<HTMLDivElement>("home");
  return (
    <div ref={scrollRef} className="h-full overflow-y-auto">
      <PageHeader title="Início" actions={data && data.total > 0 ? <AddComicsButtons /> : undefined} />
      <div className="px-6 py-6 max-desk:px-4 max-desk:py-4">
        {error && (
          <ErrorState
            title="Não foi possível carregar a tela inicial"
            message={error}
            action={
              <Button size="sm" onClick={reload}>
                Tentar novamente
              </Button>
            }
          />
        )}
        {!data && !error && <Spinner label="Carregando…" />}
        {data && data.total === 0 && <EmptyHome />}
        {data && data.total > 0 && (
          <>
            {recapYear && <RecapInvite year={recapYear} />}
            {data.continueReading[0] && <ResumeHero item={data.continueReading[0]} />}
            {data.continueReading.length > 1 && (
              <Section title="Continuar lendo" to={{ name: "continue" }}>
                <ComicShelf items={data.continueReading.slice(1)} />
              </Section>
            )}
            {suggestions.length > 0 && (
              <Section title="Recomendados" to={{ name: "suggestions" }}>
                <SuggestionShelf items={suggestions} />
              </Section>
            )}
            {data.recentlyAdded.length > 0 && (
              <Section title="Adicionados recentemente" to={{ name: "library" }}>
                <ComicShelf items={data.recentlyAdded} />
              </Section>
            )}
            {data.favorites.length > 0 && (
              <Section title="Favoritos" to={{ name: "favorites" }}>
                <ComicShelf items={data.favorites} />
              </Section>
            )}
            {data.recentlyOpened.length > 0 && (
              <Section title="Abertos recentemente" to={{ name: "recent" }}>
                <ComicShelf items={data.recentlyOpened} />
              </Section>
            )}
          </>
        )}
      </div>
    </div>
  );
}
