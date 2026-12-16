// Modelos compartilhados com o backend (espelham as structs serializadas em Rust).

import type { ReaderMode, ReadingDirection } from "./settings";

export type ComicFormat = "cbz" | "cbr" | "cb7" | "cbt" | "pdf" | "folder";
export type ReadStatus = "unread" | "reading" | "completed";
export type CoverKind = "pending" | "metadata" | "format" | "first_page" | "placeholder";
export type FieldSource = "file" | "filename" | "user";

export interface Progress {
  pageIndex: number;
  pageCount: number;
  scrollRatio: number;
  updatedAt: number;
}

export interface ComicSummary {
  id: number;
  title: string;
  fileName: string;
  format: ComicFormat;
  series: string | null;
  issueNumber: string | null;
  volume: string | null;
  writer: string | null;
  pageCount: number | null;
  coverKind: CoverKind;
  coverRev: number;
  coverError: string | null;
  favorite: boolean;
  status: ReadStatus;
  missing: boolean;
  addedAt: number;
  lastOpenedAt: number | null;
  progress: Progress | null;
}

export interface CollectionRef {
  id: number;
  name: string;
}

export interface ComicDetails extends ComicSummary {
  path: string;
  fileSize: number;
  year: number | null;
  artist: string | null;
  publisher: string | null;
  summaryText: string | null;
  coverPage: number | null;
  tags: string[];
  collections: CollectionRef[];
  fieldSources: Partial<Record<string, FieldSource>>;
  /** Escolhidos para esta HQ. `null` segue o padrão das configurações. */
  readerMode: ReaderMode | null;
  readerDirection: ReadingDirection | null;
}

export interface CoverRef {
  id: number;
  title: string;
  coverKind: CoverKind;
  coverRev: number;
  /** Uma obra de uma fonte, com a capa por outro caminho. */
  online: boolean;
}

export interface CollectionInfo {
  id: number;
  name: string;
  comicCount: number;
  createdAt: number;
  updatedAt: number;
  preview: CoverRef[];
}

export type SortKey = "title" | "added" | "opened" | "progress" | "recentProgress";

/** Campos da pesquisa avançada (`autor:`, `serie:`, `editora:`, `tag:`). */
export type SearchField = "writer" | "series" | "publisher" | "tag";

export interface FieldTerm {
  field: SearchField;
  value: string;
  exclude: boolean;
}

export interface LibraryQuery {
  text?: string;
  /** Termos prontos da pesquisa: cada um precisa aparecer (frases entre aspas chegam inteiras). */
  words?: string[];
  excludedWords?: string[];
  fields?: FieldTerm[];
  statuses?: ReadStatus[];
  excludeStatuses?: ReadStatus[];
  favoritesOnly?: boolean;
  excludeFavorites?: boolean;
  formats?: ComicFormat[];
  excludeFormats?: ComicFormat[];
  collectionId?: number;
  openedOnly?: boolean;
  sort?: SortKey;
  descending?: boolean;
  limit?: number;
}

export interface HomeData {
  total: number;
  continueReading: ComicSummary[];
  recentlyAdded: ComicSummary[];
  favorites: ComicSummary[];
  recentlyOpened: ComicSummary[];
}

export interface MetadataPatch {
  title: string;
  series: string | null;
  issueNumber: string | null;
  volume: string | null;
  year: number | null;
  writer: string | null;
  artist: string | null;
  publisher: string | null;
  summary: string | null;
  tags: string[];
}

export interface ReaderSession {
  comic: ComicSummary;
  path: string;
  pageCount: number;
  start: Progress;
  readerMode: ReaderMode | null;
  readerDirection: ReadingDirection | null;
}

type ImportItemStatus = "added" | "relinked" | "duplicate" | "skipped" | "failed";

export interface ImportItem {
  path: string;
  name: string;
  status: ImportItemStatus;
  message: string | null;
  comicId: number | null;
}

export interface ImportCounts {
  total: number;
  processed: number;
  added: number;
  skipped: number;
  failed: number;
}

export interface ImportEvent {
  jobId: number;
  phase: "scanning" | "processing" | "done" | "cancelled";
  counts: ImportCounts;
  current: string | null;
  item: ImportItem | null;
}

export interface AppInfo {
  version: string;
  tauriVersion: string;
  schemaVersion: number;
}

/** Estado do registro de diagnóstico. `e2eFault` só existe na compilação de testes E2E. */
export interface DiagnosticsStatus {
  previousRunCrashed: boolean;
  verbose: boolean;
  e2eFault?: "screen" | "reader";
}

/** Cópia automática do banco em `backups/auto/`. */
export interface BackupCopy {
  name: string;
  kind: "migration" | "daily" | "restore";
  createdAt: number;
  bytes: number;
}

export type BackupSource = { kind: "file"; path: string } | { kind: "auto"; name: string };

export interface BackupExtension {
  id: string;
  name: string;
  version: string;
  repository: string;
}

/** O que um backup traz, validado sem tocar nos dados atuais. */
export interface BackupPreview {
  kind: "file" | "auto";
  createdAt: number;
  appVersion: string | null;
  schema: number;
  older: boolean;
  counts: { comics: number; onlineSeries: number; collections: number; extensions: number };
  repositories: { name: string; url: string; keyFingerprint: string }[];
  missingExtensions: BackupExtension[];
}

export interface RestoreOutcome {
  ok: boolean;
  message: string | null;
}

/** Pasta monitorada (M06): arquivos novos nela entram sozinhos na biblioteca. */
export interface LibraryFolder {
  id: number;
  path: string;
  name: string;
  /** Falso quando a pasta não pode ser lida (rede, disco externo): as HQs dela não ficam ausentes. */
  available: boolean;
  /** Procurando ou esperando um arquivo terminar de ser copiado. */
  scanning: boolean;
  comics: number;
  missing: number;
  /** Arquivos só na nuvem (OneDrive), deixados lá. */
  cloudOnly: number;
  /** Arquivos que não abriram (até 20). Conteúdo repetido não conta. */
  problems: Array<{ name: string; message: string }>;
  problemCount: number;
  lastScanAt: number | null;
}

export interface StorageInfo {
  dataDir: string;
  databaseBytes: number;
  coversBytes: number;
  pagesBytes: number;
  /** Páginas lidas online, guardadas por 24 h. */
  onlineBytes: number;
}

export interface AppErrorInfo {
  code: string;
  message: string;
}

export const FORMAT_LABELS: Record<ComicFormat, string> = {
  cbz: "CBZ",
  cbr: "CBR",
  cb7: "CB7",
  cbt: "CBT",
  pdf: "PDF",
  folder: "Pasta de imagens",
};
