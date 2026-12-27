import { useEffect, useRef } from "react";
import { homeItems, isSeries } from "@prancha/shared/domain/library-items";
import { api } from "@prancha/shared/services/api";
import { onShortcutOpened } from "@prancha/shared/services/events";
import { useComicActions } from "../features/library/comic-actions";
import { startBlankSearch } from "../features/online/ExploreScreen";
import { useNav, type Route } from "./navigation";
import { useSettings } from "./settings-context";

const WIDGET_ROUTES = { chapter: "chapter", read: "reader", series: "series", comic: "comic" } as const;

/** A tela de um toque num widget (Widgets.kt), como `chapter:12`. `null`: só abrir o app, onde ele estava. */
export function widgetRoute(target: string): Route | null {
  if (target === "news") return { name: "notifications" };
  const [, kind, id] = /^(chapter|read|series|comic):(\d+)$/.exec(target) ?? [];
  return kind ? { name: WIDGET_ROUTES[kind as keyof typeof WIDGET_ROUTES], id: Number(id) } : null;
}

/**
 * Os atalhos do toque longo no ícone (Android) que abrem o app, e os toques nos widgets, que dizem a tela a abrir. Continuar lendo abre a mesma leitura que o Início
 * destaca, ou o Início quando não há nenhuma; com o leitor já aberto, a leitura é ele. Buscar obra abre a pesquisa nas fontes.
 */
export function useShortcuts(reading: boolean) {
  const nav = useNav();
  const actions = useComicActions();
  const { settings, loaded } = useSettings();
  const state = useRef({ nav, actions, settings, reading });
  useEffect(() => {
    state.current = { nav, actions, settings, reading };
  });

  useEffect(() => {
    // As configurações dizem se as obras das fontes contam: antes delas, o atalho espera.
    if (!loaded) return;
    const resume = async () => {
      if (state.current.reading) return;
      const online = Boolean(state.current.settings["plugins.online"]);
      const [home, series] = await Promise.all([api.home(), online ? api.seriesLibrary() : []]);
      const item = homeItems(home, series).continueReading.find((i) => isSeries(i) || !i.missing);
      const s = state.current;
      if (!item) s.nav.navigate({ name: "home" });
      else if (isSeries(item)) s.actions.readSeries(item);
      else s.actions.read(item);
    };
    const show = (route: Route | null) => {
      const { nav, reading } = state.current;
      if (!route || JSON.stringify(route) === JSON.stringify(nav.route)) return;
      // De uma leitura para outra, Voltar leva para onde a pessoa estava antes de ler.
      nav.navigate(route, { replace: reading && (route.name === "reader" || route.name === "chapter") });
    };
    const open = () =>
      void api
        .takeShortcut()
        .then((shortcut) => {
          if (shortcut === "continue") return resume();
          if (shortcut === "search") {
            startBlankSearch();
            state.current.nav.navigate({ name: "explore", search: Date.now() });
          }
          if (shortcut?.startsWith("open:")) show(widgetRoute(shortcut.slice("open:".length)));
        })
        .catch(() => undefined);
    open();
    return onShortcutOpened(open);
  }, [loaded]);
}
