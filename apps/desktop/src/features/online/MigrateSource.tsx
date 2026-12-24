import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { ArrowLeft, ArrowLeftRight, ChevronRight, RefreshCw, TriangleAlert } from "lucide-react";
import { Button, IconButton } from "../../components/Button";
import { Dialog } from "../../components/Dialog";
import { Sheet } from "../../components/Compact";
import { Spinner } from "../../components/Feedback";
import { SourceText } from "../../components/SourceText";
import { useToast } from "../../components/Toast";
import { useCompact } from "../../app/platform";
import { useNav } from "../../app/navigation";
import { languageName, runLimited, sortCandidates, type MigrationCandidate, type MigrationPlan, type SeriesCard } from "@prancha/shared/domain/online";
import { ApiError, api, errorMessage } from "@prancha/shared/services/api";
import { OnlineCover } from "./parts";

/** Fontes pesquisadas ao mesmo tempo. */
const CONCURRENT_SOURCES = 3;

let requestCounter = 0;

/**
 * Trocar a fonte da obra (M16): a lista das fontes que têm a mesma obra e, escolhida uma, o que passa para ela.
 * Lidos, posição, marcadores, downloads, favorito, acompanhamento, coleções e vínculo com o MyAnimeList passam.
 */
export function MigrateSource({ series, onClose }: { series: SeriesCard; onClose: () => void }) {
  const compact = useCompact();
  const [chosen, setChosen] = useState<MigrationCandidate | null>(null);
  const title = "Trocar de fonte";
  const body = chosen ? <Confirm from={series} to={chosen} onBack={() => setChosen(null)} onDone={onClose} /> : <Candidates series={series} onChoose={setChosen} />;
  if (compact) {
    return (
      <Sheet open title={title} onClose={onClose}>
        {body}
      </Sheet>
    );
  }
  return (
    <Dialog open size="md" title={title} icon={<ArrowLeftRight size={20} className="mt-1 text-muted" aria-hidden />} onClose={onClose}>
      {body}
    </Dialog>
  );
}

function Candidates({ series, onChoose }: { series: SeriesCard; onChoose: (c: MigrationCandidate) => void }) {
  const [found, setFound] = useState<MigrationCandidate[]>([]);
  const [pending, setPending] = useState<number | null>(null);
  const [attempt, setAttempt] = useState(0);
  const requests = useRef<string[]>([]);

  useEffect(() => {
    let alive = true;
    void (async () => {
      const sources = (await api.sources().catch(() => [])).filter((s) => s.supportsSearch);
      if (!alive) return;
      setPending(sources.length);
      await runLimited(
        sources.map((source) => async () => {
          if (!alive) return;
          const requestId = `migrate-${++requestCounter}`;
          requests.current.push(requestId);
          try {
            const results = await api.seriesMigrationCandidates(requestId, series.id, source);
            if (alive && results.length > 0) setFound((list) => sortCandidates([...list, ...results]));
          } finally {
            requests.current = requests.current.filter((r) => r !== requestId);
            if (alive) setPending((n) => (n === null ? n : n - 1));
          }
        }),
        CONCURRENT_SOURCES,
      );
    })();
    return () => {
      alive = false;
      for (const requestId of requests.current) void api.sourceCancel(requestId).catch(() => undefined);
      requests.current = [];
    };
  }, [series.id, attempt]);

  const searching = pending === null || pending > 0;
  return (
    <div aria-busy={searching}>
      {found.length > 0 && (
        <ul aria-label="Fontes com esta obra" className="-mx-2 space-y-1">
          {found.map((c) => (
            <li key={c.id}>
              <button
                type="button"
                onClick={() => onChoose(c)}
                className="flex w-full items-center gap-3 rounded-md px-2 py-2 text-left hover:bg-hover focus-visible:bg-hover active:bg-active"
              >
                <span className="w-11 shrink-0">
                  <OnlineCover series={c} className="rounded" />
                </span>
                <span className="min-w-0 flex-1">
                  <span className="block truncate font-medium">{c.sourceName ?? c.sourceId}</span>
                  <span className="block truncate text-sm text-muted">
                    <SourceText>{c.title}</SourceText>
                    {c.language && ` · ${languageName(c.language)}`}
                  </span>
                </span>
                <ChevronRight size={18} className="shrink-0 text-muted" aria-hidden />
              </button>
            </li>
          ))}
        </ul>
      )}
      {searching ? (
        <Spinner className={found.length > 0 ? "mt-3 text-muted" : "py-2 text-muted"} label={found.length > 0 ? undefined : "Procurando nas fontes…"} />
      ) : (
        found.length === 0 && (
          <div className="flex items-center gap-2 py-2">
            <p className="flex-1 text-sm text-muted">Nenhuma fonte tem esta obra.</p>
            <IconButton icon={RefreshCw} label="Procurar de novo" variant="ghost" size="sm" onClick={() => {
                setPending(null);
                setAttempt((n) => n + 1);
              }} />
          </div>
        )
      )}
    </div>
  );
}

function Confirm({ from, to, onBack, onDone }: { from: SeriesCard; to: MigrationCandidate; onBack: () => void; onDone: () => void }) {
  const nav = useNav();
  const toast = useToast();
  const [plan, setPlan] = useState<MigrationPlan | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const request = useRef<string | null>(null);

  useEffect(() => {
    const requestId = `migrate-${++requestCounter}`;
    request.current = requestId;
    let alive = true;
    api
      .seriesMigrationPreview(requestId, from.id, to.id)
      .then((p) => alive && setPlan(p))
      .catch((e) => {
        if (alive && !(e instanceof ApiError && e.code === "extension_cancelled")) setError(errorMessage(e));
      })
      .finally(() => {
        if (request.current === requestId) request.current = null;
      });
    return () => {
      alive = false;
      if (request.current === requestId) void api.sourceCancel(requestId).catch(() => undefined);
    };
  }, [from.id, to.id]);

  const migrate = useCallback(async () => {
    setBusy(true);
    try {
      await api.seriesMigrate(`migrate-${++requestCounter}`, from.id, to.id);
      toast.success(`Agora em ${to.sourceName ?? to.sourceId}`);
      onDone();
      nav.navigate({ name: "series", id: to.id }, { replace: true });
    } catch (e) {
      setError(errorMessage(e));
      setBusy(false);
    }
  }, [from.id, to, toast, onDone, nav]);

  const lost = plan ? plan.read - plan.carried : 0;
  return (
    <div>
      <div className="flex items-center gap-3">
        <IconButton icon={ArrowLeft} label="Voltar às fontes" variant="ghost" size="sm" onClick={onBack} disabled={busy} />
        <div className="w-14 shrink-0">
          <OnlineCover series={to} className="rounded" eager />
        </div>
        <div className="min-w-0 flex-1">
          <p className="truncate font-semibold">{to.sourceName ?? to.sourceId}</p>
          <p className="truncate text-sm text-muted">
            <SourceText>{to.title}</SourceText>
          </p>
        </div>
      </div>
      <div className="mt-4 min-h-6" aria-live="polite">
        {error ? (
          <p role="alert" className="text-sm text-danger">
            {error}
          </p>
        ) : !plan ? (
          <Spinner className="text-muted" label="Abrindo a obra na fonte…" />
        ) : (
          <ul className="space-y-1 text-sm" data-testid="migration-plan">
            <Line>{plural(plan.chapterCount, "capítulo", "capítulos")}</Line>
            {plan.read > 0 && <Line>{`${plan.carried} de ${plural(plan.read, "lido", "lidos")} passam`}</Line>}
            {plan.downloads > 0 && <Line>{`${plural(plan.downloads, "baixado passa", "baixados passam")}`}</Line>}
            {lost > 0 && (
              <Line warning>{lost === 1 ? "1 lido não existe nesta fonte" : `${lost} lidos não existem nesta fonte`}</Line>
            )}
          </ul>
        )}
      </div>
      <Button variant="primary" icon={ArrowLeftRight} className="mt-4 w-full" disabled={!plan || !!error} loading={busy} onClick={() => void migrate()}>
        Trocar
      </Button>
    </div>
  );
}

function Line({ children, warning }: { children: ReactNode; warning?: boolean }) {
  return (
    <li className={warning ? "flex items-center gap-1.5 text-attention" : "text-fg"}>
      {warning && <TriangleAlert size={14} aria-hidden />}
      {children}
    </li>
  );
}

const plural = (n: number, one: string, many: string) => (n === 1 ? `1 ${one}` : `${n} ${many}`);
