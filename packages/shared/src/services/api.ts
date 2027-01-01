// Única porta de entrada para os comandos nativos. Erros chegam como { code, message } em português.

import { invoke, type Channel } from "@tauri-apps/api/core";
import type {
  AppErrorInfo,
  AppInfo,
  BackupCopy,
  BackupPreview,
  BackupSource,
  CollectionInfo,
  DiagnosticsStatus,
  RestoreOutcome,
  ComicDetails,
  ComicSummary,
  HomeData,
  LibraryQuery,
  MetadataPatch,
  ReadStatus,
  ReaderSession,
  LibraryFolder,
  StorageInfo,
} from "../domain/types";
import type { GuidedPage, GuidedRegion } from "../domain/guided";
import type { BatchAction, BatchOutcome, BatchSelection } from "../domain/library-selection";
import type { FeedPage, FeedState } from "../domain/chapter-feed";
import type { Bookmark, BookmarkTarget, SeriesBookmark } from "../domain/bookmarks";
import type { ReadingLogEntry } from "../domain/reading-log";
import type { RecapHistory } from "../domain/recap";
import type {
  BrowsePage,
  ChapterSession,
  CatalogItem,
  CatalogQuery,
  ComicOrigin,
  DownloadView,
  InstalledExtension,
  PendingUpdate,
  UpdateAllReport,
  RepositoryInfo,
  RepositoryPreview,
  LibrarySeries,
  RecommendedList,
  SeriesCard,
  ChapterReadInfo,
  SeriesView,
  SimilarReport,
  MigrationCandidate,
  MigrationPlan,
  SourceSummary,
  Suggestion,
} from "../domain/online";
import type { ReaderMode, ReadingDirection } from "../domain/settings";
import type { UpdateProgress, UpdatesHistory, UpdatesSnapshot } from "../domain/updates";
import type { TelemetryStatus } from "../domain/telemetry";
import type { AccountDevice, AccountProvider, AccountStatus, SyncStatus } from "../domain/account";
import type { MalCandidate, MalSeriesStatus, MalStatus } from "../domain/mal";
import type { NotificationAction, NotificationCategory, NotificationPage, NotificationQuery, NotificationTarget } from "../domain/notifications";

export class ApiError extends Error {
  code: string;
  constructor(info: AppErrorInfo) {
    super(info.message);
    this.code = info.code;
  }
}

function normalizeError(e: unknown): ApiError {
  if (e instanceof ApiError) return e;
  if (e && typeof e === "object" && "message" in e) {
    const o = e as { code?: unknown; message: unknown };
    return new ApiError({ code: typeof o.code === "string" ? o.code : "unknown", message: String(o.message) });
  }
  return new ApiError({ code: "unknown", message: typeof e === "string" ? e : "Ocorreu um erro inesperado." });
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw normalizeError(e);
  }
}

export function errorMessage(e: unknown): string {
  return normalizeError(e).message;
}

/** O que a pessoa estava tentando abrir, para a verificação começar pela mesma página. */
export type VerifiableSite = { chapterId: number } | { seriesId: number } | { sourceId: string };

export const api = {
  appInfo: () => call<AppInfo>("get_app_info"),
  getSettings: () => call<Record<string, unknown>>("get_settings"),
  setSetting: (key: string, value: unknown) => call<void>("set_setting", { key, value }),

  listComics: (query: LibraryQuery) => call<ComicSummary[]>("list_comics", { query }),
  home: () => call<HomeData>("get_home"),
  comic: (id: number) => call<ComicDetails>("get_comic", { id }),
  tags: () => call<string[]>("list_tags"),
  updateMetadata: (id: number, patch: MetadataPatch) => call<ComicDetails>("update_metadata", { id, patch }),
  setFavorite: (id: number, favorite: boolean) => call<void>("set_favorite", { id, favorite }),
  setReadStatus: (id: number, status: Exclude<ReadStatus, "reading">) => call<void>("set_read_status", { id, status }),
  resetProgress: (id: number) => call<void>("reset_progress", { id }),
  removeComic: (id: number, deleteOriginal: boolean) =>
    call<{ trashed: boolean }>("remove_comic", { id, deleteOriginal }),
  relocateComic: (id: number, force: boolean, path?: string) =>
    call<{ picked: boolean; matched: boolean; updated: boolean; path: string | null }>("relocate_comic", {
      id,
      force,
      path: path ?? null,
    }),
  revealComic: (id: number) => call<void>("reveal_comic", { id }),
  openDataDir: () => call<void>("open_data_dir"),

  diagnosticsLog: (level: "error" | "warn" | "info", scope: string, message: string, detail?: string) =>
    call<void>("diagnostics_log", { level, scope, message, detail: detail ?? null }),
  diagnosticsStatus: () => call<DiagnosticsStatus>("diagnostics_status"),
  diagnosticsReport: () => call<string>("diagnostics_report"),
  diagnosticsOpenLogs: () => call<void>("diagnostics_open_logs"),

  backupList: () => call<BackupCopy[]>("backup_list"),
  /** `null` quando a pessoa cancela o diálogo de salvar. */
  backupExport: () => call<string | null>("backup_export"),
  backupPick: () => call<string | null>("backup_pick"),
  backupInspect: (source: BackupSource) => call<BackupPreview>("backup_inspect", { source }),
  /** Prepara a troca e reinicia o app. */
  backupRestore: (source: BackupSource) => call<void>("backup_restore", { source }),
  backupStatus: () => call<RestoreOutcome | null>("backup_status"),

  pickImportPaths: (mode: "files" | "folder") => call<string[] | null>("pick_import_paths", { mode }),
  startImport: (paths: string[]) => call<number>("start_import", { paths }),
  cancelImport: (jobId: number) => call<boolean>("cancel_import", { jobId }),

  openComic: (id: number) => call<ReaderSession>("open_comic", { id }),
  /** Android: a HQ aberta por outro app que a interface ainda não mostrou (some ao ser lida). */
  takeOpenedComic: () => call<number | null>("take_opened_comic"),
  /** Android: o atalho do ícone ou o toque num widget que abriu o app e ainda não foi atendido (some ao ser lido). */
  takeShortcut: () => call<"continue" | "search" | `open:${string}` | null>("take_shortcut"),
  /** Android: tela cheia do leitor, sem as barras do sistema. No desktop não faz nada. */
  setImmersive: (on: boolean) => call<void>("screen_immersive", { on }),
  /** Android: cor atrás das barras do sistema e tom dos ícones, iguais ao tema. No desktop não faz nada. */
  setSystemBars: (dark: boolean, color: string) => call<void>("screen_bars", { dark, color }),
  /** Android: abre o teclado no campo já focado, sem esperar um toque nele. No desktop não faz nada. */
  showKeyboard: () => call<void>("screen_keyboard"),
  /** Android: o Voltar na tela inicial manda o app para segundo plano. */
  leaveApp: () => call<void>("screen_leave"),
  saveProgress: (id: number, pageIndex: number, pageCount: number, scrollRatio: number) =>
    call<ReadStatus>("save_progress", { id, pageIndex, pageCount, scrollRatio }),
  setPdfPageCount: (id: number, pageCount: number) => call<void>("set_pdf_page_count", { id, pageCount }),
  pendingPdfCovers: () => call<number[]>("pending_pdf_covers"),
  savePdfCover: (id: number, image: Uint8Array, pageCount: number | null) =>
    call<void>("save_pdf_cover", { id, image: Array.from(image), pageCount }),
  reportPdfCoverFailure: (id: number, message: string) => call<void>("report_pdf_cover_failure", { id, message }),

  guidedPage: (comicId: number, pageIndex: number, rtl: boolean) => call<GuidedPage | null>("guided_page", { comicId, pageIndex, rtl }),
  guidedAnalyzeImage: (comicId: number, pageIndex: number, rtl: boolean, image: Uint8Array) =>
    call<GuidedPage>("guided_analyze_image", { comicId, pageIndex, rtl, image: Array.from(image) }),
  guidedSaveCorrections: (comicId: number, pageIndex: number, regions: GuidedRegion[]) =>
    call<void>("guided_save_corrections", { comicId, pageIndex, regions }),
  guidedClearCorrections: (comicId: number, pageIndex: number) => call<void>("guided_clear_corrections", { comicId, pageIndex }),

  collections: () => call<CollectionInfo[]>("list_collections"),
  createCollection: (name: string) => call<number>("create_collection", { name }),
  renameCollection: (id: number, name: string) => call<void>("rename_collection", { id, name }),
  deleteCollection: (id: number) => call<void>("delete_collection", { id }),
  setComicCollections: (comicId: number, collectionIds: number[]) =>
    call<void>("set_comic_collections", { comicId, collectionIds }),
  addToCollection: (collectionId: number, comicIds: number[]) =>
    call<void>("add_to_collection", { collectionId, comicIds }),
  /** A mesma ação para várias HQs e obras (M26). Tudo ou nada. */
  libraryBatch: (selection: BatchSelection, action: BatchAction) => call<BatchOutcome>("library_batch", { selection, action }),
  removeFromCollection: (collectionId: number, comicId: number) =>
    call<void>("remove_from_collection", { collectionId, comicId }),

  storageInfo: () => call<StorageInfo>("storage_info"),
  clearCoverCache: () => call<number>("clear_cover_cache"),
  clearPageCache: () => call<number>("clear_page_cache"),
  clearOnlineCache: () => call<number>("clear_online_cache"),
  regenerateCovers: () => call<void>("regenerate_covers"),
  verifyLibrary: () => call<{ missing: number; restored: number }>("verify_library"),
  libraryFolders: () => call<LibraryFolder[]>("library_folders_list"),
  libraryFolderAdd: (path: string) => call<LibraryFolder[]>("library_folder_add", { path }),
  libraryFolderRemove: (id: number) => call<LibraryFolder[]>("library_folder_remove", { id }),
  libraryFolderRescan: (id: number) => call<void>("library_folder_rescan", { id }),

  updatesSnapshot: () => call<UpdatesSnapshot>("updates_snapshot"),
  updatesCheck: () => call<UpdatesSnapshot>("updates_check"),
  updatesDecline: (version: string) => call<void>("updates_decline", { version }),
  updatesNotesShown: (version: string) => call<void>("updates_notes_shown", { version }),
  updatesInstall: (onProgress: Channel<UpdateProgress>) => call<void>("updates_install", { onProgress }),
  updatesCancel: () => call<void>("updates_cancel"),
  updatesHistory: (force: boolean) => call<UpdatesHistory>("updates_history", { force }),
  updatesOpenRelease: (version: string) => call<void>("updates_open_release", { version }),
  /** Abre o formulário do GitHub já preenchido; quem envia é a pessoa, lá. */
  openImprovementForm: (title: string, text: string) => call<void>("open_improvement_form", { title, text }),
  /** Abre no navegador a página pública com as métricas do projeto no GitHub. O app não consulta nada. */
  openProjectOverview: () => call<void>("open_project_overview"),

  repositories: () => call<RepositoryInfo[]>("repositories_list"),
  repositoriesRecommended: (refresh: boolean) => call<RecommendedList>("repositories_recommended", { refresh }),
  repositoryPreview: (address: string) => call<RepositoryPreview>("repository_preview", { address }),
  repositoryAdd: (address: string, fingerprint: string) => call<RepositoryInfo>("repository_add", { address, fingerprint }),
  repositoryAcceptKey: (id: string, fingerprint: string) => call<RepositoryInfo>("repository_accept_key", { id, fingerprint }),
  repositoryRemove: (id: string) => call<void>("repository_remove", { id }),
  repositorySetEnabled: (id: string, enabled: boolean) => call<RepositoryInfo>("repository_set_enabled", { id, enabled }),
  repositorySync: (id: string) => call<RepositoryInfo>("repository_sync", { id }),
  repositoriesSyncAll: () => call<RepositoryInfo[]>("repositories_sync_all"),

  extensionCatalog: (query: CatalogQuery) => call<CatalogItem[]>("extension_catalog", { query }),
  extensionCatalogLanguages: () => call<string[]>("extension_catalog_languages"),
  extensions: () => call<InstalledExtension[]>("extensions_list"),
  extensionInstall: (repositoryId: string, extensionId: string) => call<InstalledExtension>("extension_install", { repositoryId, extensionId }),
  extensionUpdate: (id: string) => call<InstalledExtension>("extension_update", { id }),
  extensionUpdates: () => call<PendingUpdate[]>("extension_updates"),
  extensionsUpdateAll: () => call<UpdateAllReport>("extensions_update_all"),
  extensionRemove: (id: string) => call<void>("extension_remove", { id }),
  extensionSetEnabled: (id: string, enabled: boolean) => call<InstalledExtension>("extension_set_enabled", { id, enabled }),

  sources: () => call<SourceSummary[]>("sources_list"),
  sourcePopular: (requestId: string, source: SourceSummary, page: number, kind: string | null) =>
    call<BrowsePage>("source_popular", { requestId, extensionId: source.extensionId, sourceId: source.sourceId, page, kind }),
  sourceLatest: (requestId: string, source: SourceSummary, page: number, kind: string | null) =>
    call<BrowsePage>("source_latest", { requestId, extensionId: source.extensionId, sourceId: source.sourceId, page, kind }),
  sourceSearch: (requestId: string, source: SourceSummary, query: string, page: number, kind: string | null) =>
    call<BrowsePage>("source_search", { requestId, extensionId: source.extensionId, sourceId: source.sourceId, query, page, kind }),
  sourceCancel: (requestId: string) => call<void>("source_cancel", { requestId }),

  /** Confere uma obra que a lista deixou em `pending`. `null`: ela não pode aparecer. */
  seriesCheck: (requestId: string, id: number) => call<SeriesCard | null>("series_check", { requestId, id }),
  /** As obras de uma lista guardada pela tela, sem consultar a fonte. As que não podem aparecer ficam de fora. */
  seriesCards: (ids: number[]) => call<SeriesCard[]>("series_cards", { ids }),
  seriesStored: (id: number) => call<SeriesView>("series_stored", { id }),
  seriesOpen: (requestId: string, id: number) => call<SeriesView>("series_open", { requestId, id }),
  seriesSetFollowing: (id: number, following: boolean) => call<SeriesCard>("series_set_following", { id, following }),
  seriesSetChapterSort: (id: number, sort: "asc" | "desc") => call<SeriesCard>("series_set_chapter_sort", { id, sort }),
  /** A mesma obra já guardada por outra fonte ou como arquivos (M24). Só informa: nada é bloqueado. */
  seriesSimilar: (id: number) => call<SimilarReport>("series_similar", { id }),
  seriesMigrationCandidates: (requestId: string, id: number, source: SourceSummary) =>
    call<MigrationCandidate[]>("series_migration_candidates", { requestId, id, extensionId: source.extensionId, sourceId: source.sourceId }),
  seriesMigrationPreview: (requestId: string, from: number, to: number) => call<MigrationPlan>("series_migration_preview", { requestId, from, to }),
  seriesMigrate: (requestId: string, from: number, to: number) => call<MigrationPlan>("series_migrate", { requestId, from, to }),
  seriesBookmarks: (id: number) => call<SeriesBookmark[]>("series_bookmarks", { id }),
  bookmarksList: (target: BookmarkTarget) => call<Bookmark[]>("bookmarks_list", { target }),
  bookmarkToggle: (target: BookmarkTarget, pageIndex: number) => call<boolean>("bookmark_toggle", { target, pageIndex }),
  /** O que o leitor mediu da leitura de agora, para o Recap. */
  readingLogRecord: (entry: ReadingLogEntry) => call<void>("reading_log_record", { entry }),
  readingLogClear: () => call<void>("reading_log_clear"),
  /** `refresh`: antes, traz as leituras dos outros aparelhos da conta. */
  recapHistory: (refresh: boolean) => call<RecapHistory>("recap_history", { refresh }),
  /** `png` em base64. `false` quando a pessoa cancela. */
  recapImageSave: (year: number, png: string) => call<boolean>("recap_image_save", { year, png }),
  /** Só no Android. */
  recapImageShare: (year: number, png: string) => call<void>("recap_image_share", { year, png }),
  bookmarkRemove: (id: number) => call<void>("bookmark_remove", { id }),
  seriesSetHiddenGroups: (id: number, hidden: string[]) => call<SeriesView>("series_set_hidden_groups", { id, hidden }),
  seriesSetReaderMode: (id: number, mode: ReaderMode) => call<void>("series_set_reader_mode", { id, mode }),
  seriesSetReaderDirection: (id: number, direction: ReadingDirection) => call<void>("series_set_reader_direction", { id, direction }),
  /** `null` volta ao padrão das configurações. */
  comicSetReaderMode: (id: number, mode: ReaderMode | null) => call<void>("comic_set_reader_mode", { id, mode }),
  comicSetReaderDirection: (id: number, direction: ReadingDirection | null) => call<void>("comic_set_reader_direction", { id, direction }),
  chapterOpen: (requestId: string, id: number) => call<ChapterSession>("chapter_open", { requestId, id }),
  /** A página na tela de um capítulo online passa na frente na fila da fonte. */
  chapterFocus: (id: number, index: number) => call<void>("chapter_focus", { id, index }),
  chapterSaveProgress: (id: number, pageIndex: number, pageCount: number, scrollRatio: number) => call<void>("chapter_save_progress", { id, pageIndex, pageCount, scrollRatio }),
  chapterResetProgress: (id: number) => call<void>("chapter_reset_progress", { id }),
  chapterAcknowledge: (id: number) => call<ChapterReadInfo>("chapter_acknowledge", { id }),
  chapterReadingStart: (id: number) => call<ChapterReadInfo>("chapter_reading_start", { id }),
  chapterReadingTouch: (id: number) => call<boolean>("chapter_reading_touch", { id }),
  chapterReadingEnd: (id: number) => call<ChapterReadInfo>("chapter_reading_end", { id }),
  chapterReadingComplete: (id: number) => call<ChapterReadInfo>("chapter_reading_complete", { id }),
  /** Novidades (M21): capítulos que chegaram nas obras da biblioteca. */
  chapterFeed: (query: { state?: FeedState; before?: number; limit?: number }) => call<FeedPage>("chapter_feed", { query }),
  chaptersSetRead: (ids: number[], read: boolean) => call<ChapterReadInfo[]>("chapters_set_read", { ids, read }),
  chaptersMarkPreviousRead: (id: number) => call<ChapterReadInfo[]>("chapters_mark_previous_read", { id }),
  seriesRefreshFollowing: (requestId: string) => call<SeriesCard[]>("series_refresh_following", { requestId }),
  onlineStop: () => call<void>("online_stop"),
  seriesFollowing: () => call<SeriesCard[]>("series_following"),
  seriesLibrary: () => call<LibrarySeries[]>("series_library"),
  /** Os recomendados do dia, do melhor para o pior. Calculados no aparelho, sem consultar as fontes. */
  seriesSuggestions: () => call<Suggestion[]>("series_suggestions"),
  seriesSuggestionDismiss: (id: number, dismissed: boolean) => call<void>("series_suggestion_dismiss", { id, dismissed }),
  seriesSetFavorite: (id: number, favorite: boolean) => call<void>("series_set_favorite", { id, favorite }),
  seriesSetCollections: (id: number, collectionIds: number[]) => call<void>("series_set_collections", { id, collectionIds }),
  addSeriesToCollection: (collectionId: number, ids: number[]) => call<void>("series_add_to_collection", { collectionId, ids }),
  removeSeriesFromCollection: (collectionId: number, id: number) => call<void>("series_remove_from_collection", { collectionId, id }),
  seriesSetRead: (id: number, read: boolean) => call<void>("series_set_read", { id, read }),
  seriesForget: (id: number) => call<void>("series_forget", { id }),
  /** Termina quando a janela do site fecha, e diz se o site liberou. */
  sourceVerify: (site: VerifiableSite) => call<boolean>("source_verify", { ...site }),
  /** Apaga os cookies dos sites das fontes no navegador do sistema (Android). */
  sourcesClearCookies: () => call<void>("sources_clear_cookies"),
  comicOrigin: (id: number) => call<ComicOrigin | null>("comic_origin", { id }),

  downloads: (limit: number) => call<DownloadView[]>("downloads_list", { limit }),
  downloadsEnqueue: (chapterIds: number[]) => call<number[]>("downloads_enqueue", { chapterIds }),
  downloadPause: (id: number) => call<void>("download_pause", { id }),
  downloadResume: (id: number) => call<void>("download_resume", { id }),
  downloadCancel: (id: number) => call<void>("download_cancel", { id }),
  downloadRetry: (id: number) => call<void>("download_retry", { id }),
  downloadNow: (id: number) => call<void>("download_now", { id }),
  downloadsPauseAll: () => call<void>("downloads_pause_all"),
  downloadsResumeAll: () => call<void>("downloads_resume_all"),
  downloadsCancelAll: () => call<void>("downloads_cancel_all"),
  downloadsClearFinished: () => call<number>("downloads_clear_finished"),

  notificationsList: (query: NotificationQuery) => call<NotificationPage>("notifications_list", { query }),
  notificationsUnread: () => call<number>("notifications_unread"),
  notificationsSetRead: (ids: number[], read: boolean) => call<number>("notifications_set_read", { ids, read }),
  notificationsMarkAllRead: (category?: NotificationCategory) => call<number>("notifications_mark_all_read", { category: category ?? null }),
  notificationsRemove: (ids: number[]) => call<number>("notifications_remove", { ids }),
  notificationsClearRead: () => call<number>("notifications_clear_read"),
  notificationTarget: (id: number, action?: NotificationAction) => call<NotificationTarget>("notification_target", { id, action: action ?? null }),
  notificationsNativeStatus: () => call<{ permission: "granted" | "denied" | "prompt" }>("notifications_native_status"),
  notificationsNativeTest: () => call<{ permission: "granted" | "denied" | "prompt" }>("notifications_native_test"),

  telemetryStatus: () => call<TelemetryStatus>("telemetry_status"),
  telemetrySetConsent: (granted: boolean) => call<TelemetryStatus>("telemetry_set_consent", { granted }),
  telemetryResetId: () => call<TelemetryStatus>("telemetry_reset_id"),
  telemetryForget: () => call<TelemetryStatus>("telemetry_forget"),
  telemetryRecord: (events: unknown[]) => call<number>("telemetry_record", { events }),
  telemetryReady: () => call<void>("telemetry_ready"),

  accountStatus: () => call<AccountStatus>("account_status"),
  accountSignIn: (provider: AccountProvider) => call<AccountStatus>("account_sign_in", { provider }),
  accountCancel: () => call<void>("account_cancel"),
  accountDeliverRedirect: (url: string) => call<boolean>("account_deliver_redirect", { url }),
  accountSignOut: () => call<void>("account_sign_out"),
  accountDevices: () => call<AccountDevice[]>("account_devices"),
  accountRemoveDevice: (id: string) => call<boolean>("account_remove_device", { id }),
  /** O caminho do arquivo salvo, ou `null` se a pessoa cancelou. */
  accountExport: () => call<string | null>("account_export"),
  accountDelete: () => call<void>("account_delete"),
  syncStatus: () => call<SyncStatus>("sync_status"),
  syncNow: () => call<void>("sync_now"),

  malStatus: () => call<MalStatus>("mal_status"),
  malConnect: () => call<MalStatus>("mal_connect"),
  malConnectCancel: () => call<void>("mal_connect_cancel"),
  malDisconnect: () => call<number>("mal_disconnect"),
  malSeries: (seriesId: number, lookup: boolean) => call<MalSeriesStatus>("mal_series", { seriesId, lookup }),
  malSearch: (seriesId: number, query: string) => call<MalCandidate[]>("mal_search", { seriesId, query }),
  malLink: (seriesId: number, malId: number) => call<MalSeriesStatus>("mal_link", { seriesId, malId }),
  malUnlink: (seriesId: number) => call<MalSeriesStatus>("mal_unlink", { seriesId }),
  malResetLink: (seriesId: number) => call<MalSeriesStatus>("mal_reset_link", { seriesId }),
  malRetry: () => call<number>("mal_retry"),
  malDiscardFailed: () => call<number>("mal_discard_failed"),
  malOpen: (malId: number) => call<void>("mal_open", { malId }),
};
