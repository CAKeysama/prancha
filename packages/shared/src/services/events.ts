import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { ComponentProgress, DownloadView } from "../domain/online";
import type { ImportEvent } from "../domain/types";

const EVENTS = {
  import: "import:progress",
  library: "library:changed",
  folders: "library:folders",
  covers: "covers:progress",
  downloads: "downloads:changed",
  component: "component:progress",
  notifications: "notifications:changed",
  notificationActivate: "notifications:activate",
  mal: "mal:changed",
  account: "account:changed",
  sync: "sync:changed",
  comicOpened: "comic:opened",
  shortcutOpened: "shortcut:opened",
  extensionUpdates: "extensions:updates",
} as const;

/** O Tauri desliga em outra volta do laço e pode falhar (a janela já fechou): não há mais nada a desligar. */
async function stop(off: UnlistenFn) {
  try {
    await off();
  } catch {
    /* o ouvinte já não existe */
  }
}

/** Liga um ouvinte do Tauri; devolve a função que o desliga, mesmo antes de ele ficar pronto (segura em StrictMode). */
export function cancellable(start: () => Promise<UnlistenFn>): () => void {
  let off: UnlistenFn | undefined;
  let cancelled = false;
  try {
    start()
      .then((fn) => {
        if (cancelled) void stop(fn);
        else off = fn;
      })
      .catch(() => undefined);
  } catch {
    /* fora do Tauri (testes): sem eventos */
  }
  return () => {
    cancelled = true;
    if (off) void stop(off);
  };
}

const subscribe = <T,>(event: string, handler: (payload: T) => void) => cancellable(() => listen<T>(event, (e) => handler(e.payload)));

export const onImportProgress = (h: (e: ImportEvent) => void) => subscribe<ImportEvent>(EVENTS.import, h);
export const onLibraryChanged = (h: () => void) => subscribe<unknown>(EVENTS.library, () => h());
export const onLibraryFolders = (h: () => void) => subscribe<unknown>(EVENTS.folders, () => h());
export const onDownloadChanged = (h: (e: DownloadView) => void) => subscribe<DownloadView>(EVENTS.downloads, h);
export const onComponentProgress = (h: (e: ComponentProgress) => void) => subscribe<ComponentProgress>(EVENTS.component, h);
export const onCoversProgress = (h: (e: { total: number; done: number }) => void) =>
  subscribe<{ total: number; done: number }>(EVENTS.covers, h);
/** `created` traz o id de uma notificação nova; sem ele, a mudança veio da própria interface. */
export const onNotificationsChanged = (h: (e: { unread: number; created?: number }) => void) =>
  subscribe<{ unread: number; created?: number }>(EVENTS.notifications, h);
/** Clique numa notificação do sistema operacional. */
export const onNotificationActivated = (h: (e: { id: number }) => void) => subscribe<{ id: number }>(EVENTS.notificationActivate, h);

export const onAccountChanged = (h: () => void) => subscribe<unknown>(EVENTS.account, () => h());
export const onSyncChanged = (h: () => void) => subscribe<unknown>(EVENTS.sync, () => h());

export const onMalChanged = (h: () => void) => subscribe<unknown>(EVENTS.mal, () => h());

/** Android: uma HQ aberta por outro app (gerenciador de arquivos) já entrou na biblioteca; o id sai de `takeOpenedComic`. */
export const onComicOpened = (h: () => void) => subscribe<unknown>(EVENTS.comicOpened, () => h());
/** Android: um atalho do ícone ou um widget abriu o app; qual foi sai de `takeShortcut`. */
export const onShortcutOpened = (h: () => void) => subscribe<unknown>(EVENTS.shortcutOpened, () => h());
/** Mudou o número de extensões instaladas com versão nova (sincronização, instalação, atualização). */
export const onExtensionUpdates = (h: (e: { count: number }) => void) => subscribe<{ count: number }>(EVENTS.extensionUpdates, h);
