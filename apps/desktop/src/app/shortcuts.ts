import { useEffect, useRef } from "react";
import { homeItems, isSeries } from "@prancha/shared/domain/library-items";
import { api } from "@prancha/shared/services/api";
import { onShortcutOpened } from "@prancha/shared/services/events";
import { useComicActions } from "../features/library/comic-actions";
import { startBlankSearch } from "../features/online/ExploreScreen";
import { useNav } from "./navigation";
import { useSettings } from "./settings-context";

/**
 * Os atalhos do toque longo no ícone (Android) que abrem o app. Continuar lendo abre a mesma leitura que o Início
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
    const open = () =>
      void api
        .takeShortcut()
        .then((shortcut) => {
          if (shortcut === "continue") return resume();
          if (shortcut === "search") {
            startBlankSearch();
            state.current.nav.navigate({ name: "explore", search: Date.now() });
          }
        })
        .catch(() => undefined);
    open();
    return onShortcutOpened(open);
  }, [loaded]);
}
