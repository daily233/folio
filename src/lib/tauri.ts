import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { StorageModes, DocumentPreview, DriveConfig, LibrarySnapshot, UpdateCheckResult } from "../types/vault";

export function isTauriEnv(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function toAssetUrl(absPath?: string | null): string | null {
  if (!absPath) return null;
  if (!isTauriEnv()) return null;
  return convertFileSrc(absPath);
}

type MediaInfo = { baseUrl: string; token: string };
let mediaInfo: MediaInfo | undefined;
let pendingInfo: Promise<MediaInfo> | undefined;

export function getMediaServerInfo() {
  // Share startup IPC with early thumbnail requests. Retry after a transient failure.
  return pendingInfo ??= invoke<MediaInfo>("get_media_server_info").then(info => {
    mediaInfo = info;
    return info;
  }).catch(error => {
    pendingInfo = undefined;
    throw error;
  });
}

function mediaUrl(info: MediaInfo, route: "media" | "thumb", id: string) {
  return `${info.baseUrl}/${route}/${encodeURIComponent(id)}?token=${encodeURIComponent(info.token)}`;
}

export function cachedVideoSource(id: string) {
  return mediaInfo && mediaUrl(mediaInfo, "media", id);
}

export function videoPoster(id: string, coverPath?: string | null) {
  return toAssetUrl(coverPath) ?? (mediaInfo && mediaUrl(mediaInfo, "thumb", id));
}

export async function thumbnailSource(id: string, revision: string) {
  const url = mediaUrl(await getMediaServerInfo(), "thumb", id);
  return `${url}&v=${encodeURIComponent(revision)}`;
}

export async function videoSource(id: string, path: string) {
  if (!isTauriEnv()) return null;
  try {
    return mediaUrl(await getMediaServerInfo(), "media", id);
  } catch {
    return toAssetUrl(path);
  }
}

// Browser-only demo snapshot so `npm run dev` in a plain browser also renders cleanly.
const DEMO_SNAPSHOT: LibrarySnapshot = {
  rootPath: "D:\\FolioVault",
  folders: [
    {
      id: "f-bg",
      parentId: null,
      name: "背景",
      relativePath: "背景",
      icon: "mountain",
      color: "#4ade80",
      children: [
        {
          id: "f-bg-city",
          parentId: "f-bg",
          name: "赛博夜景",
          relativePath: "背景/赛博夜景",
          icon: "mountain",
          color: "#38bdf8",
          children: [],
        },
      ],
    },
    {
      id: "f-post",
      parentId: null,
      name: "后期",
      relativePath: "后期",
      icon: "lamp",
      color: "#f87171",
      children: [
        {
          id: "f-mask",
          parentId: "f-post",
          name: "遮罩",
          relativePath: "后期/遮罩",
          icon: "playBox",
          color: "#a78bfa",
          children: [],
        },
        {
          id: "f-overlay",
          parentId: "f-post",
          name: "叠加",
          relativePath: "后期/叠加",
          icon: "playBox",
          color: "#60a5fa",
          children: [],
        },
      ],
    },
    {
      id: "f-docs",
      parentId: null,
      name: "文档",
      relativePath: "文档",
      icon: "book",
      color: "#f472b6",
      children: [
        {
          id: "f-pdf",
          parentId: "f-docs",
          name: "PDF",
          relativePath: "文档/PDF",
          icon: "tray",
          color: "#f472b6",
          children: [],
        },
        {
          id: "f-excel",
          parentId: "f-docs",
          name: "Excel",
          relativePath: "文档/Excel",
          icon: "layers",
          color: "#34d399",
          children: [],
        },
        {
          id: "f-txt",
          parentId: "f-docs",
          name: "TXT",
          relativePath: "文档/TXT",
          icon: "nib",
          color: "#f472b6",
          children: [],
        },
      ],
    },
    {
      id: "f-3d",
      parentId: null,
      name: "Blender",
      relativePath: "Blender",
      icon: "cube3d",
      color: "#22d3ee",
      children: [],
    },
  ],
  assets: [
    {
      id: "demo-1",
      name: "Cyberpunk_Alley.png",
      relativePath: "背景/赛博夜景/Cyberpunk_Alley.png",
      absPath: "D:\\FolioVault\\背景\\赛博夜景\\Cyberpunk_Alley.png",
      folderId: "f-bg-city",
      fileType: "image",
      format: "PNG",
      sizeBytes: 15518924,
      width: 3840,
      height: 2160,
      rating: 5,
      pinned: true,
      tags: ["夜景", "光影"],
      note: "霓虹反射光影参考",
      palette: ["#0f172a", "#1e1b4b", "#2563eb", "#38bdf8", "#ec4899"],
      syncStatus: "synced",
      createdAt: "2026-12-26 14:20",
      modifiedAt: "2026-12-26 14:20",
      demoArt: "cyber",
    },
    {
      id: "demo-2",
      name: "复古噪点_胶片_08.mov",
      relativePath: "后期/遮罩/复古噪点_胶片_08.mov",
      absPath: "D:\\FolioVault\\后期\\遮罩\\复古噪点_胶片_08.mov",
      folderId: "f-mask",
      fileType: "video",
      format: "MOV",
      sizeBytes: 192937984,
      width: 3840,
      height: 2160,
      durationSec: 12,
      fps: "60 fps",
      codec: "ProRes 4444",
      rating: 5,
      pinned: false,
      tags: ["遮罩", "胶片"],
      note: "片头叠加复古胶片颗粒",
      palette: ["#1e1b4b", "#4c1d95", "#8b5cf6", "#ec4899", "#f5d0fe"],
      syncStatus: "synced",
      createdAt: "2026-12-26 16:05",
      modifiedAt: "2026-12-26 16:05",
      demoArt: "liquid",
    },
    {
      id: "demo-3",
      name: "Brand_Guidelines_2026.pdf",
      relativePath: "文档/PDF/Brand_Guidelines_2026.pdf",
      absPath: "D:\\FolioVault\\文档\\PDF\\Brand_Guidelines_2026.pdf",
      folderId: "f-pdf",
      fileType: "doc",
      format: "PDF",
      sizeBytes: 6710886,
      rating: 4,
      pinned: false,
      tags: ["规范"],
      note: "视觉规范手册",
      palette: [],
      syncStatus: "synced",
      createdAt: "2026-12-25 18:10",
      modifiedAt: "2026-12-25 18:10",
    },
    {
      id: "demo-4",
      name: "Shot_Schedule_Q1.xlsx",
      relativePath: "文档/Excel/Shot_Schedule_Q1.xlsx",
      absPath: "D:\\FolioVault\\文档\\Excel\\Shot_Schedule_Q1.xlsx",
      folderId: "f-excel",
      fileType: "doc",
      format: "XLSX",
      sizeBytes: 430080,
      rating: 4,
      pinned: false,
      tags: ["排期"],
      note: "镜头排期表",
      palette: [],
      syncStatus: "synced",
      createdAt: "2026-12-26 11:30",
      modifiedAt: "2026-12-26 11:30",
    },
    {
      id: "demo-5",
      name: "Mecha_Head_Rig.blend",
      relativePath: "Blender/Mecha_Head_Rig.blend",
      absPath: "D:\\FolioVault\\Blender\\Mecha_Head_Rig.blend",
      folderId: "f-3d",
      fileType: "model3d",
      format: "BLEND",
      sizeBytes: 67633152,
      rating: 5,
      pinned: false,
      tags: ["3D", "绑定"],
      note: "Blender 4.3 机甲头部模型",
      palette: [],
      syncStatus: "synced",
      createdAt: "2026-12-26 20:00",
      modifiedAt: "2026-12-26 20:00",
    },
    {
      id: "demo-6",
      name: "Prompt_Notes.txt",
      relativePath: "文档/TXT/Prompt_Notes.txt",
      absPath: "D:\\FolioVault\\文档\\TXT\\Prompt_Notes.txt",
      folderId: "f-txt",
      fileType: "doc",
      format: "TXT",
      sizeBytes: 12480,
      rating: 4,
      pinned: false,
      tags: ["脚本"],
      note: "镜头光影词条",
      palette: [],
      syncStatus: "synced",
      createdAt: "2026-12-26 19:02",
      modifiedAt: "2026-12-26 19:02",
      demoText: "镜头语言备忘：\n- 35mm anamorphic, low-key rim light\n- 冷青环境光 + 暖琥珀主光",
    },
  ],
  driveConfig: {
    enabled: false,
    syncDeletions: true,
    deleteMode: "trash",
    clientId: "",
    clientSecret: "",
    rootFolderName: "FolioVault",
  },
  syncLogs: [
    {
      id: "log-1",
      timestamp: "20:20:00",
      action: "init",
      detail: "演示模式（在 Tauri 桌面端运行以启用本地磁盘与 Google Drive 同步）",
      status: "ok",
    },
  ],
};

const demoVaults = new Map([[DEMO_SNAPSHOT.rootPath, DEMO_SNAPSHOT]]);
let recentVaults = [DEMO_SNAPSHOT.rootPath];

let demoModes: StorageModes = { importMode: "copy", localDeleteMode: "trash" };
type StorageSettings = StorageModes & { vaultRoot: string; defaultVaultRoot: string; recentVaults: string[] };

export type CacheStats = {
  thumbnailCacheDir: string;
  enabled: boolean;
  count: number;
  sizeBytes: number;
};

export const vaultApi = {
  getThumbnailCache: () => invoke<CacheStats>("get_thumbnail_cache"),
  clearThumbnailCache: () => invoke<CacheStats>("clear_thumbnail_cache"),
  changeThumbnailCache: (path: string, enabled: boolean) =>
    invoke<CacheStats>("change_thumbnail_cache", { path, enabled }),
  saveVideoThumbnailCache: (assetId: string, dataUrl: string) =>
    invoke<boolean>("save_video_thumbnail_cache", { assetId, dataUrl }),
  async pickCacheDirectory() {
    return open({ directory: true, multiple: false, title: "选择缩略图缓存目录" });
  },

  async setStorageModes({ importMode, localDeleteMode }: StorageModes) {
    if (isTauriEnv()) return invoke<void>("set_storage_modes", { importMode, localDeleteMode });
    demoModes = { importMode, localDeleteMode };
  },
  async getStorageSettings(): Promise<StorageSettings> {
    if (isTauriEnv()) return invoke("get_storage_settings");
    return { ...demoModes, vaultRoot: recentVaults[0], defaultVaultRoot: DEMO_SNAPSHOT.rootPath, recentVaults };
  },

  async switchVaultDirectory(targetPath: string, migrateExisting: boolean, current: LibrarySnapshot) {
    if (isTauriEnv()) return invoke<LibrarySnapshot>("switch_vault_directory", { targetPath, migrateExisting });
    demoVaults.set(current.rootPath, current);
    if (migrateExisting && demoVaults.has(targetPath)) throw new Error("迁移请选择空目录");
    const next = structuredClone(migrateExisting ? current : demoVaults.get(targetPath) ??
      { ...DEMO_SNAPSHOT, assets: [], folders: [], syncLogs: [] });
    next.assets.forEach(a => { a.absPath = a.absPath.replace(next.rootPath, targetPath); });
    next.rootPath = targetPath;
    recentVaults = [targetPath, ...recentVaults.filter(p => p !== targetPath)].slice(0, 8);
    return next;
  },

  async disconnectGoogleDrive() {
    return invoke<LibrarySnapshot>("disconnect_google_drive");
  },

  getLibrary: () => invoke<LibrarySnapshot>("get_library"),
  async initLibrary(rootPath?: string): Promise<LibrarySnapshot> {
    if (!isTauriEnv()) return structuredClone(DEMO_SNAPSHOT);
    return invoke<LibrarySnapshot>("init_library", { rootPath: rootPath ?? null });
  },

  async rescanLibrary(): Promise<LibrarySnapshot> {
    if (!isTauriEnv()) return structuredClone(DEMO_SNAPSHOT);
    return invoke<LibrarySnapshot>("rescan_library");
  },

  async pickVaultDirectory(): Promise<string | null> {
    if (!isTauriEnv()) return "D:\\FolioDemo";
    const selected = await open({ directory: true, multiple: false, title: "选择资产库本地根目录" });
    return typeof selected === "string" ? selected : null;
  },

  async pickImportFiles(): Promise<string[]> {
    if (!isTauriEnv()) return [];
    const selected = await open({ directory: false, multiple: true, title: "导入图片、视频或文档资产" });
    if (Array.isArray(selected)) return selected;
    if (typeof selected === "string") return [selected];
    return [];
  },

  async pickSaveFramePath(defaultName: string): Promise<string | null> {
    if (!isTauriEnv()) return null;
    const path = await save({
      defaultPath: defaultName,
      filters: [{ name: "PNG Image", extensions: ["png"] }],
    });
    return path ?? null;
  },

  async createFolder(
    parentId: string | null,
    name: string,
    icon: string,
    color: string,
  ): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("create_folder", { parentId, name, icon, color });
  },

  async updateFolderStyle(folderId: string, icon: string, color: string): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("update_folder_style", { folderId, icon, color });
  },

  async setFolderCover(folderId: string, assetId: string): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("set_folder_cover", { folderId, assetId });
  },

  async deleteFolder(folderId: string): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("delete_folder", { folderId });
  },

  async moveAssetsToFolder(assetIds: string[], targetFolderId: string): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("move_assets_to_folder", { assetIds, targetFolderId });
  },

  async updateAssetMeta(payload: {
    assetId: string;
    name?: string;
    tags?: string[];
    note?: string;
    rating?: number;
    pinned?: boolean;
  }): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("update_asset_meta", { payload });
  },

  async deleteAssets(assetIds: string[]): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("delete_assets", { assetIds });
  },

  readDocumentPreview(path: string) {
    return invoke<DocumentPreview>("read_document_preview", { path });
  },

  importFiles(paths: string[], targetFolderId: string | null) {
    return invoke<{ snapshot: LibrarySnapshot; files: number; directories: number; pending: boolean }>("import_files", { paths, targetFolderId });
  },

  async startNativeDrag(paths: string[]): Promise<void> {
    if (!isTauriEnv()) return;
    await invoke("start_native_drag", { paths });
  },

  async openInDefaultApp(path: string): Promise<void> {
    if (!isTauriEnv()) return;
    await invoke("open_in_default_app", { path });
  },

  async revealInExplorer(path: string): Promise<void> {
    if (!isTauriEnv()) return;
    await invoke("reveal_in_explorer", { path });
  },

  async copyImageToClipboard(path: string): Promise<void> {
    if (!isTauriEnv()) throw new Error("请在桌面版中复制图片");
    await invoke("copy_image_to_clipboard", { path });
  },

  async copyFileToClipboard(paths: string[]): Promise<void> {
    if (!isTauriEnv()) return;
    await invoke("copy_file_to_clipboard", { paths });
  },

  async saveVideoCover(assetId: string, pngBase64: string): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("save_video_cover", { assetId, pngBase64 });
  },

  async saveCapturedFrame(pngBase64: string, savePath: string): Promise<void> {
    if (!isTauriEnv()) return;
    await invoke("save_captured_frame", { pngBase64, savePath });
  },

  async readTextPreview(path: string): Promise<string> {
    if (!isTauriEnv()) return "";
    return invoke<string>("read_text_preview", { path });
  },

  async updateDriveConfig(config: DriveConfig): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("update_drive_config", { config });
  },

  async startGoogleOAuth(
    clientId: string,
    clientSecret: string,
    rootFolderName: string,
  ): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("start_google_oauth", {
      clientId,
      clientSecret,
      rootFolderName,
    });
  },

  async syncDriveNow(): Promise<LibrarySnapshot> {
    return invoke<LibrarySnapshot>("sync_drive_now");
  },

  async getAppVersion(): Promise<string> {
    if (!isTauriEnv()) return "0.3.0";
    return invoke<string>("get_app_version");
  },

  async checkForUpdates(): Promise<UpdateCheckResult> {
    if (!isTauriEnv()) {
      return {
        currentVersion: "0.3.0",
        latestVersion: "0.3.0",
        hasUpdate: false,
        releaseNotes: "",
        releaseUrl: "https://github.com/daily233/folio/releases",
      };
    }
    return invoke<UpdateCheckResult>("check_for_updates");
  },

  async downloadAndInstallUpdate(downloadUrl: string, assetName: string): Promise<string> {
    return invoke<string>("download_and_install_update", { downloadUrl, assetName });
  },
};
