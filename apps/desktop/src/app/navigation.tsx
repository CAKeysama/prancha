import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from "react";

export type Route =
  | { name: "home" }
  /** "Ver tudo" dos recomendados do Início. */
  | { name: "suggestions" }
  | { name: "library" }
  | { name: "continue" }
  | { name: "recent" }
  | { name: "favorites" }
  | { name: "collections" }
  | { name: "collection"; id: number }
  | { name: "comic"; id: number }
  /** `page` abre numa página escolhida (um marcador, M15) em vez de onde a leitura parou. */
  | { name: "reader"; id: number; page?: number }
  | { name: "chapter"; id: number; page?: number }
  /** `search` muda a cada pedido de pesquisa em branco (o atalho do ícone no Android), para a tela recomeçar. */
  | { name: "explore"; search?: number }
  | { name: "series"; id: number }
  | { name: "downloads" }
  | { name: "extensions" }
  | { name: "repositories" }
  | { name: "plugins" }
  | { name: "notifications" }
  /** O Recap do ano, em tela cheia. */
  | { name: "recap" }
  /** `focus`: a opção a destacar ao abrir (um resultado da pesquisa nas configurações). */
  | { name: "settings"; section?: string; focus?: string }
  /** Só no celular: o destino "Mais" da navegação inferior. */
  | { name: "more" };

interface Nav {
  route: Route;
  stack: Route[];
  /** `push` empilha mesmo uma rota de primeiro nível (no celular, as telas abertas a partir de "Mais"). */
  navigate: (r: Route, opts?: { replace?: boolean; push?: boolean }) => void;
  back: () => void;
  canGoBack: boolean;
}

const Ctx = createContext<Nav | null>(null);

export function useNav(): Nav {
  const v = useContext(Ctx);
  if (!v) throw new Error("useNav fora do NavigationProvider");
  return v;
}

/** Rotas de primeiro nível (barra lateral) zeram o histórico. */
const TOP_LEVEL = new Set(["home", "library", "continue", "recent", "favorites", "collections", "explore", "downloads", "extensions", "repositories", "plugins", "notifications", "settings", "more"]);

export function NavigationProvider({ children, initial = { name: "home" } }: { children: ReactNode; initial?: Route }) {
  const [stack, setStack] = useState<Route[]>([initial]);
  const navigate = useCallback((r: Route, opts?: { replace?: boolean; push?: boolean }) => {
    setStack((s) => {
      if (opts?.replace) return [...s.slice(0, -1), r];
      if (TOP_LEVEL.has(r.name) && !opts?.push) return [r];
      return [...s.slice(-20), r];
    });
  }, []);
  const back = useCallback(() => setStack((s) => (s.length > 1 ? s.slice(0, -1) : [{ name: "home" }])), []);
  const value = useMemo<Nav>(
    () => ({ route: stack[stack.length - 1]!, stack, navigate, back, canGoBack: stack.length > 1 }),
    [stack, navigate, back],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

/** Item da barra lateral a destacar: detalhes e leitor herdam a seção de onde vieram. */
export function sectionOf(stack: Route[]): Route["name"] {
  for (let i = stack.length - 1; i >= 0; i--) {
    const r = stack[i]!;
    if (r.name === "collection") return "collections";
    if (r.name === "suggestions") return "home";
    if (r.name !== "comic" && r.name !== "series" && r.name !== "reader" && r.name !== "chapter" && r.name !== "recap") return r.name;
  }
  return "library";
}
