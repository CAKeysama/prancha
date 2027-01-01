import { useEffect, useRef, useState } from "react";
import { Sparkles } from "lucide-react";
import "@fontsource/dela-gothic-one/latin-400.css";
import { buildRecap, defaultRecapYear, recapYears, type RecapHistory } from "@prancha/shared/domain/recap";
import { api, errorMessage } from "@prancha/shared/services/api";
import { pageUrl } from "@prancha/shared/services/urls";
import { Button } from "../../components/Button";
import { cn } from "../../components/cn";
import { EmptyState, ErrorState, Spinner } from "../../components/Feedback";
import { useNav } from "../../app/navigation";
import { IS_ANDROID } from "../../app/platform";
import { useLeaveFullscreenOnClose } from "../reader/fullscreen";
import { loadImages } from "./covers";
import { coverWorks, type RecapData } from "./scenes";
import { markRecapSeen } from "./season";
import { drawShareImage } from "./share-image";
import { mountStage } from "./stage";
import styles from "./recap.css?inline";

/** Largura das páginas da maratona: elas passam correndo ao fundo. */
const PAGE_WIDTH = 480;

async function prepare(history: RecapHistory, year: number, now: number): Promise<RecapData> {
  const recap = buildRecap(history, year, now);
  const pages = recap.marathon?.pages.map(({ comic, page }) => `${pageUrl(comic, page)}?w=${PAGE_WIDTH}`) ?? [];
  const images = await loadImages(history, coverWorks(recap), pages);
  return { recap, history, images, years: recapYears(history).filter((other) => other !== year), shares: IS_ANDROID };
}

/** O Recap do ano, em tela cheia. Com a conta, junta as leituras de todos os aparelhos. */
export default function RecapScreen() {
  const { back } = useNav();
  useLeaveFullscreenOnClose();
  const host = useRef<HTMLDivElement>(null);
  const [history, setHistory] = useState<RecapHistory | null>(null);
  const [year, setYear] = useState<number | null>(null);
  const [data, setData] = useState<RecapData | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [overlay, setOverlay] = useState(false);

  useEffect(() => {
    let live = true;
    api
      .recapHistory(true)
      .then((found) => {
        if (!live) return;
        setYear(defaultRecapYear(recapYears(found), Date.now()));
        setHistory(found);
      })
      .catch((e) => live && setError(errorMessage(e)));
    return () => {
      live = false;
    };
  }, []);

  useEffect(() => {
    if (!history || year === null) return;
    let live = true;
    let ready: RecapData | null = null;
    prepare(history, year, Date.now())
      .then((prepared) => {
        ready = prepared;
        if (live) setData(prepared);
        else prepared.images.release();
      })
      .catch((e) => live && setError(errorMessage(e)));
    return () => {
      live = false;
      ready?.images.release();
      setData(null);
    };
  }, [history, year]);

  useEffect(() => {
    if (!data || !host.current) return;
    markRecapSeen(data.recap.year);
    // O visual do Recap não mistura com o do app: ele fica num shadow DOM.
    const shadow = host.current.shadowRoot ?? host.current.attachShadow({ mode: "open" });
    const style = document.createElement("style");
    style.textContent = styles;
    const root = document.createElement("div");
    root.className = "root";
    shadow.replaceChildren(style, root);
    let busy = false;
    /** Um clique de cada vez, e a falha aparece por cima da tela. */
    const once = (work: () => Promise<string | null>) => {
      if (busy) return;
      busy = true;
      work()
        .then((message) => message && stage.toast(message))
        .catch((e) => stage.toast(errorMessage(e)))
        .finally(() => (busy = false));
    };
    const stage = mountStage(root, data, {
      close: back,
      year: setYear,
      overlay: setOverlay,
      save: (art) => once(async () => ((await api.recapImageSave(data.recap.year, (await drawShareImage(data, art)).base64())) ? (IS_ANDROID ? "Imagem salva na galeria" : "Imagem salva") : null)),
      share: (art) =>
        once(async () => {
          if (IS_ANDROID) {
            await api.recapImageShare(data.recap.year, (await drawShareImage(data, art)).base64());
            return null;
          }
          // A cópia começa no clique e espera a imagem: depois de uma espera, o navegador recusaria.
          const png = drawShareImage(data, art).then((image) => image.blob);
          await navigator.clipboard.write([new ClipboardItem({ "image/png": png })]).catch(() => {
            throw new Error("Não foi possível copiar a imagem. Use o botão de salvar.");
          });
          return "Imagem copiada";
        }),
    });
    return stage.destroy;
  }, [data, back]);

  const empty = history !== null && year === null;
  // Com a galeria aberta, o Voltar do Android vale Esc (android-back.ts procura um diálogo na página).
  return (
    <div className="relative h-full overflow-hidden bg-bg">
      <div ref={host} className={cn("absolute inset-0", !data && "hidden")} data-testid="recap" role={overlay ? "dialog" : undefined} aria-label={overlay ? "Perfis de leitura" : undefined} />
      {!data && (
        <div className="flex h-full items-center justify-center p-6">
          {error ? (
            <ErrorState title="Não foi possível montar o Recap" message={error} action={<Button onClick={back}>Voltar</Button>} />
          ) : empty ? (
            <EmptyState icon={Sparkles} title="Seu Recap ainda está vazio" actions={<Button onClick={back}>Voltar</Button>}>
              Ele aparece depois de alguns capítulos lidos.
            </EmptyState>
          ) : (
            <Spinner label="Montando o seu Recap…" />
          )}
        </div>
      )}
    </div>
  );
}
