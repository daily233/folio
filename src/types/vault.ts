export type FileTypeKey = "image" | "video" | "doc" | "model3d" | "project" | "audio";

export type LayoutMode = "waterfall" | "grid" | "list";

export interface Asset {
  id: string;
  name: string;
  relativePath: string;
  absPath: string;
  folderId: string;
  fileType: FileTypeKey | string;
  format: string;
  sizeBytes: number;
  width?: number | null;
  height?: number | null;
  durationSec?: number | null;
  fps?: string | null;
  codec?: string | null;
  rating: number;
  pinned: boolean;
  tags: string[];
  note: string;
  palette: string[];
  coverPath?: string | null;
  driveFileId?: string | null;
  syncStatus: string;
  createdAt: string;
  modifiedAt: string;
  /** Optional browser-demo art tag when running outside Tauri */
  demoArt?: string;
  demoText?: string;
}

export interface FolderNode {
  id: string;
  parentId?: string | null;
  name: string;
  relativePath: string;
  icon: string;
  color: string;
  driveFolderId?: string | null;
  coverAssetId?: string | null;
  children: FolderNode[];
}

export interface DriveConfig {
  enabled: boolean;
  syncDeletions: boolean;
  deleteMode: "trash" | "permanent" | string;
  clientId: string;
  clientSecret: string;
  hasBuiltInOAuth?: boolean;
  tokenExpiresAt?: number | null;
  connected?: boolean;
  rootFolderId?: string | null;
  rootFolderName: string;
  accountEmail?: string | null;
  lastPageToken?: string | null;
}

export interface SyncLogEntry {
  id: string;
  timestamp: string;
  action: string;
  detail: string;
  status: "ok" | "syncing" | "error" | string;
}

export interface LibrarySnapshot {
  rootPath: string;
  folders: FolderNode[];
  assets: Asset[];
  driveConfig: DriveConfig;
  syncLogs: SyncLogEntry[];
}

export interface UpdateCheckResult {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  releaseNotes: string;
  publishedAt?: string | null;
  releaseUrl: string;
  downloadUrl?: string | null;
  assetName?: string | null;
  assetSize?: number | null;
}

export interface UpdateProgress {
  stage: "downloading" | "installing";
  message?: string | null;
  downloaded: number;
  total: number;
  percent: number;
}

export interface DocumentPreview {
  kind: "pdf" | "docx" | "spreadsheet" | "pptx" | "text" | "unsupported";
  title?: string | null;
  author?: string | null;
  pageCount?: number | null;
  wordCount?: number | null;
  charCount?: number | null;
  lineCount?: number | null;
  textContent: string;
  truncated: boolean;
  paragraphs: { level: number; text: string }[];
  sheets: { name: string; totalRows: number; totalCols: number; rows: string[][]; truncated: boolean }[];
  slides: { index: number; title: string; texts: string[] }[];
  fileSize?: number;
}

export type DocumentSummary = { path: string; title?: string | null; author?: string | null; stats: string };

export type StorageModes = {
  importMode: "copy" | "move";
  localDeleteMode: "trash" | "permanent";
};
