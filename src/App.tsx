import { DiscoverView, NetworkSettings } from "./components/DiscoverView";
import { useStudio } from "./components/Studio";
import { SettingsModal, type SettingsTab } from "./components/SettingsModal";
import { FolioLogo } from "./components/FolioLogo";
import { matchesAssetSearch } from "./lib/pinyinSearch";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { confirm } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { VaultSettingsModal } from "./components/VaultSettingsModal";
import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { AssetThumbnail } from "./components/AssetCard";
import { ContextMenu, type ContextMenuState } from "./components/ContextMenu";
import { DriveSyncModal } from "./components/DriveSyncModal";
import { InCanvasViewer } from "./components/InCanvasViewer";
import { InspectorDrawer } from "./components/InspectorDrawer";
import { NewFolderModal } from "./components/NewFolderModal";
import { Sidebar } from "./components/Sidebar";
import { UpdateModal } from "./components/UpdateModal";
import { FILE_TYPES, FILTER_FORMATS, FORMAT_ACCENT, formatBytes, formatDuration } from "./lib/fileTypes";
import { collectSubtreeIds, findFolderNode, getFolderPathParts } from "./lib/folderTree";
import { getMediaServerInfo, isTauriEnv, vaultApi } from "./lib/tauri";
import type {
  Asset,
  FolderNode,
  DocumentSummary,
  DriveConfig,
  LayoutMode,
  LibrarySnapshot,
  UpdateCheckResult,
  UpdateProgress,
} from "./types/vault";

const desktop = isTauriEnv() ? getCurrentWindow() : null;

function blankCanvas(e: React.MouseEvent) {
  return e.target instanceof Element && !e.target.closest("[data-asset],button,input,a,select,textarea,[role=button]");
}

const phases = { import: "导入中", delete: "删除中", move: "移动中", enrichment: "提取元数据" };
type Job = { phase: keyof typeof phases; done: number; total: number };

// Keep progress ticks isolated from the asset grid.
function JobProgress() {
  const [last, setLast] = useState<Job>();
  const [jobs, setJobs] = useState<Partial<Record<Job["phase"], Job>>>({});
  useEffect(() => {
    if (!desktop) return;
    const off = listen<Job>("folio://job-progress", ({ payload }) => {
      if (payload.total) setLast(payload);
      setJobs(prev => ({ ...prev, [payload.phase]: payload.done < payload.total ? payload : undefined }));
    });
    return () => { void off.then(stop => stop()); };
  }, []);
  const active = jobs.import ?? jobs.delete ?? jobs.move ?? jobs.enrichment;
  const job = active ?? last;
  return (
    <div className={`absolute z-30 bottom-4 right-4 pointer-events-none rounded-full bg-[#202026]/95 border border-white/10 shadow-lg px-4 py-2 text-xs text-zinc-200 tabular-nums transition-opacity duration-300 ${active ? "opacity-100" : "opacity-0"}`}>
      {job && <>{phases[job.phase]} {job.done} / {job.total}
        <div className="mt-1 h-0.5 rounded bg-white/10">
          <div className="bg-sky-400 h-full" style={{ width: (job.done / job.total * 100) + "%" }} />
        </div>
      </>}
    </div>
  );
}

export default function App() {
  const [maximized, setMaximized] = useState(false);
  useEffect(() => {
    if (!desktop) return;
    const sync = () => { void desktop.isMaximized().then(setMaximized); };
    sync();
    const listener = desktop.onResized(sync);
    return () => { void listener.then(stop => stop()); };
  }, []);
  const [snapshot, setSnapshot] = useState<LibrarySnapshot | null>(null);
  const [activeNav, setActiveNav] = useState<string>("all");
  const [layout, setLayout] = useState<LayoutMode>("waterfall");
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [inspectorOpen, setInspectorOpen] = useState(true);
  const [filterOpen, setFilterOpen] = useState(false);

  // Filters & search
  const searchInputRef = useRef<HTMLInputElement>(null);
  const [search, setSearch] = useState("");
  const deferredSearch = React.useDeferredValue(search.trim());
  const [filterFormat, setFilterFormat] = useState("");
  const [filterRating, setFilterRating] = useState(0);

  // Selection & In-Canvas Expansion (occupies ONLY center canvas; left/right stay visible!)
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [renameTrigger, setRenameTrigger] = useState(0);

  // Modals & Menus
  const [folderModal, setFolderModal] = useState<{ open: boolean; parentId: string | null }>({
    open: false,
    parentId: null,
  });
  const [oauthError, setOAuthError] = useState("");
  const [settingsTab, setSettingsTab] = useState<SettingsTab | null>(null);
  const [switching, setSwitching] = useState(false);
  const [filterTag, setFilterTag] = useState("");
  const [syncing, setSyncing] = useState(false);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [toast, setToast] = useState<string | null>(null);

  // App Updates
  const [appVersion, setAppVersion] = useState("0.4.0");

  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [downloadingUpdate, setDownloadingUpdate] = useState(false);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [updateResult, setUpdateResult] = useState<UpdateCheckResult | null>(null);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgress | null>(null);

  // Unified Direct Drag (inside window -> folder drop; leaving window edge -> native OS drag-out!)
  const [draggingIds, setDraggingIds] = useState<string[]>([]);
  const [dragCursor, setDragCursor] = useState<{ x: number; y: number } | null>(null);
  const [hoverDropFolderId, setHoverDropFolderId] = useState<string | null>(null);
  const didDragRef = useRef(false);
  const nativeDragFiredRef = useRef(false);
  const videoCaptureRef = useRef<(() => string | null) | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const showToast = useCallback((msg: string) => {
    setToast(msg);
    if (toastTimerRef.current) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => setToast(null), 2800);
  }, []);

  const updateChecked = useRef(false);
  const runUpdateCheck = useCallback(async (silent = false) => {
    if (silent && updateChecked.current) return;
    updateChecked.current = true;
    if (!silent) {
      setCheckingUpdate(true);
      setUpdateError(null);
    }
    try {
      const res = await vaultApi.checkForUpdates();
      setUpdateResult(res);
      setAppVersion(res.currentVersion);
      if (silent && res.hasUpdate) {
        showToast(`发现新版本 v${res.latestVersion}，点击查看更新`);
      }
    } catch (err) {
      if (!silent) {
        setUpdateError(String(err));
      }
    } finally {
      if (!silent) setCheckingUpdate(false);
    }
  }, [showToast]);

  // Initialize library + listen to Rust filesystem watcher & updater progress events
  useEffect(() => {
    if (isTauriEnv()) void getMediaServerInfo().catch(() => undefined);
    vaultApi
      .initLibrary()
      .then((snap) => {
        setSnapshot(snap);
        if (snap.assets.length > 0) setSelectedIds([snap.assets[0].id]);
      })
      .catch((err) => showToast(`初始化失败：${String(err)}`));

    vaultApi.getAppVersion().then(setAppVersion).catch(() => {});

    const startupTimer = window.setTimeout(() => {
      if (isTauriEnv()) {
        runUpdateCheck(true);
      }
    }, 3000);

    if (!isTauriEnv()) {
      return () => window.clearTimeout(startupTimer);
    }

    let unlistenFs: (() => void) | undefined;
    let disposed = false;
    let refreshTimer: number | undefined;
    let refreshing = false;
    let dirty = false;
    const refresh = () => {
      dirty = true;
      if (refreshing || disposed) return;
      refreshing = true;
      refreshTimer = window.setTimeout(async () => {
        dirty = false;
        try {
          const next = await vaultApi.getLibrary();
          if (!disposed) setSnapshot(prev => prev?.rootPath === next.rootPath ? next : prev);
        } catch { /* A vault switch can temporarily close the index. */ }
        finally { refreshing = false; if (dirty) refresh(); }
      }, 180);
    };
    const silent = ["folio://sync-updated", "folio://enrichment-updated"].map(name => listen(name, refresh));
    silent.push(listen<{message:string}>("folio://clipped",({payload})=>{refresh();showToast(payload.message)}));
    let unlistenProgress: (() => void) | undefined;
    listen("folio://fs-changed", () => {
      vaultApi
        .rescanLibrary()
        .then(setSnapshot)
        .catch(() => {});
    }).then((fn) => {
      unlistenFs = fn;
    });
    listen<UpdateProgress>("folio://update-progress", (event) => {
      setUpdateProgress(event.payload);
    }).then((fn) => {
      unlistenProgress = fn;
    });
    return () => {
      window.clearTimeout(startupTimer);
      unlistenFs?.();
      disposed = true;
      window.clearTimeout(refreshTimer);
      silent.forEach(off => void off.then(stop => stop()));
      unlistenProgress?.();
    };
  }, [showToast, runUpdateCheck]);

  const folders = snapshot?.folders ?? [];
  const assets = snapshot?.assets ?? [];
  const driveConfig: DriveConfig = snapshot?.driveConfig ?? {
    enabled: false,
    syncDeletions: true,
    deleteMode: "trash",
    clientId: "",
    clientSecret: "",
    rootFolderName: "FolioVault",
  };

  const popularTags = useMemo(() => {
    const counts = new Map<string, number>();
    for (const asset of assets) {
      for (const tag of asset.tags) counts.set(tag, (counts.get(tag) ?? 0) + 1);
    }
    return [...counts.keys()].sort((a, b) => counts.get(b)! - counts.get(a)!).slice(0, 12);
  }, [assets]);

  const visibleAssets = useMemo(() => {
    return assets.filter((a) => {
      if (activeNav === "uncategorized" && a.folderId) return false;
      if (filterTag && !a.tags.includes(filterTag)) return false;
      if (activeNav.startsWith("type:") && a.fileType !== activeNav.slice(5)) return false;
      if (activeNav.startsWith("folder:")) {
        const hit = findFolderNode(activeNav.slice(7), folders);
        if (hit) {
          const subtree = collectSubtreeIds(hit.node);
          if (!subtree.includes(a.folderId)) return false;
        }
      }
      if (filterFormat && a.format !== filterFormat) return false;
      if (filterRating > 0 && a.rating < filterRating) return false;
      return !deferredSearch || matchesAssetSearch([a.name, a.format, a.note, a.relativePath], a.tags, deferredSearch);
    });
  }, [assets, folders, activeNav, filterTag, filterFormat, filterRating, deferredSearch]);

  const selectedAssets = useMemo(
    () => assets.filter((a) => selectedIds.includes(a.id)),
    [assets, selectedIds],
  );

  const expandedAsset = useMemo(
    () => (expandedId ? visibleAssets.find((a) => a.id === expandedId) ?? null : null),
    [visibleAssets, expandedId],
  );

  // ---------- Unified Direct Drag Handler (NO drag buttons!) ----------
  const handleStartPointerDrag = useCallback(
    (e: React.MouseEvent, ids: string[]) => {
      if (e.button !== 0) return;
      const startX = e.clientX;
      const startY = e.clientY;
      didDragRef.current = false;
      nativeDragFiredRef.current = false;

      const onMove = (ev: MouseEvent) => {
        const dx = ev.clientX - startX;
        const dy = ev.clientY - startY;
        if (!didDragRef.current && Math.hypot(dx, dy) < 6) return;

        if (!didDragRef.current) {
          didDragRef.current = true;
          setDraggingIds(ids);
        }
        setDragCursor({ x: ev.clientX, y: ev.clientY });

        // Hand off seamlessly to OS native drag-out when cursor nears/leaves window edge!
        const nearEdge =
          ev.clientX <= 4 ||
          ev.clientY <= 4 ||
          ev.clientX >= window.innerWidth - 4 ||
          ev.clientY >= window.innerHeight - 4;

        if (nearEdge && !nativeDragFiredRef.current) {
          nativeDragFiredRef.current = true;
          const paths = ids
            .map((id) => assets.find((a) => a.id === id)?.absPath)
            .filter((p): p is string => Boolean(p));

          cleanup();
          if (paths.length > 0) {
            if (isTauriEnv()) {
              vaultApi.startNativeDrag(paths).catch((err) => showToast(`拖出失败：${String(err)}`));
            } else {
              showToast(`✓ 桌面端将直接拖出 ${paths.length} 个无损原文件`);
            }
          }
        }
      };

      const cleanup = () => {
        window.removeEventListener("mousemove", onMove);
        window.removeEventListener("mouseup", onUp);
        setDraggingIds([]);
        setDragCursor(null);
        setHoverDropFolderId(null);
      };

      const onUp = () => {
        cleanup();
        setTimeout(() => {
          didDragRef.current = false;
        }, 40);
      };

      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", onUp);
    },
    [assets, showToast],
  );

  // ---------- Mutations (Local Disk + Google Drive Real-Time Sync) ----------
  const handleCreateFolder = async (
    parentId: string | null,
    name: string,
    icon: string,
    color: string,
  ) => {
    if (!isTauriEnv()) {
      setSnapshot((prev) => {
        if (!prev) return prev;
        const newNode = {
          id: `f-${Date.now()}`,
          parentId,
          name,
          relativePath: name,
          icon,
          color,
          children: [],
        };
        const insert = (nodes: typeof prev.folders): typeof prev.folders =>
          nodes.map((n) =>
            n.id === parentId
              ? { ...n, children: [...n.children, { ...newNode, relativePath: `${n.relativePath}/${name}` }] }
              : { ...n, children: insert(n.children) },
          );
        return {
          ...prev,
          folders: parentId ? insert(prev.folders) : [...prev.folders, newNode],
        };
      });
      showToast(`✓ 已新建目录「${name}」（本地 + Drive 镜像）`);
      return;
    }
    try {
      const next = await vaultApi.createFolder(parentId, name, icon, color);
      setSnapshot(next);
      showToast(`✓ 已新建目录「${name}」`);
    } catch (err) {
      showToast(`新建目录失败：${String(err)}`);
    }
  };

  const handleMoveAssets = async (ids: string[], targetFolderId: string) => {
    // Avoid generating duplicate filenames when dropping back onto the same folder.
    const requested = new Set(ids);
    const assetIds = assets.filter(a => requested.has(a.id) && a.folderId !== targetFolderId).map(a => a.id);
    if (assetIds.length === 0) return;
    if (!isTauriEnv()) {
      setSnapshot((prev) => {
        if (!prev) return prev;
        return {
          ...prev,
          assets: prev.assets.map((a) =>
            assetIds.includes(a.id) ? { ...a, folderId: targetFolderId } : a,
          ),
        };
      });
      const parts = getFolderPathParts(targetFolderId, folders);
      showToast(`✓ 已移至 ${parts.join("/") || "根目录"}`);
      return;
    }
    try {
      const next = await vaultApi.moveAssetsToFolder(assetIds, targetFolderId);
      setSnapshot(next);
      showToast(`✓ 已移动 ${assetIds.length} 项`);
    } catch (err) {
      showToast(`移动失败：${String(err)}`);
    }
  };

  const handleUpdateMeta = async (payload: {
    assetId: string;
    name?: string;
    tags?: string[];
    note?: string;
    rating?: number;
    pinned?: boolean;
  }) => {
    if (!isTauriEnv()) {
      setSnapshot((prev) => {
        if (!prev) return prev;
        return {
          ...prev,
          assets: prev.assets.map((a) =>
            a.id === payload.assetId
              ? {
                  ...a,
                  name: payload.name ?? a.name,
                  tags: payload.tags ?? a.tags,
                  note: payload.note ?? a.note,
                  rating: payload.rating ?? a.rating,
                  pinned: payload.pinned ?? a.pinned,
                }
              : a,
          ),
        };
      });
      return;
    }
    try {
      const next = await vaultApi.updateAssetMeta(payload);
      setSnapshot(next);
    } catch (err) {
      showToast(`保存失败：${String(err)}`);
    }
  };

  const handleDeleteAssets = async (assetIds: string[]) => {
    if (assetIds.length === 0) return;
    if (expandedId && assetIds.includes(expandedId)) setExpandedId(null);

    if (!isTauriEnv()) {
      setSnapshot((prev) => {
        if (!prev) return prev;
        return { ...prev, assets: prev.assets.filter((a) => !assetIds.includes(a.id)) };
      });
      setSelectedIds([]);
      showToast(`已删除 ${assetIds.length} 项（同步至 Google Drive）`);
      return;
    }
    try {
      const next = await vaultApi.deleteAssets(assetIds);
      setSnapshot(next);
      const removed = new Set(assetIds);
      setSelectedIds(ids => ids.filter(id => !removed.has(id)));
      showToast(`已删除 ${assetIds.length} 项`);
    } catch (err) {
      showToast(`删除失败：${String(err)}`);
    }
  };

  const [externalDrop, setExternalDrop] = useState<string | null>(null);
  const [summary, setSummary] = useState<DocumentSummary>();
  const currentFolder = activeNav.startsWith("folder:") ? activeNav.slice(7) : null;
  const importPaths = useCallback(async (paths: string[], folder: string | null) => {
    if (!paths.length) return;
    try {
      const { snapshot: next, files, directories: dirs, pending } = await vaultApi.importFiles(paths, folder);
      setSnapshot(next);
      showToast(files || dirs
        ? `已导入 ${files} 个文件${dirs ? ` · ${dirs} 个目录` : ""}${pending ? " · Drive 待同步" : ""}`
        : "已跳过库内或不可导入的路径");
    } catch (err) {
      showToast(`导入失败：${String(err)}`);
    }
  }, [showToast]);

  const handleImportFiles = async (folder = currentFolder) => {
    try { await importPaths(await vaultApi.pickImportFiles(), folder); }
    catch (error) { showToast(String(error)); }
  };

  const openMenu = (e: React.MouseEvent, canvas: boolean, node?: FolderNode) => {
    e.preventDefault();
    e.stopPropagation();
    const item = (label: string, run: () => unknown, danger = false) => ({
      label, id: label, group: danger ? 2 : 1, danger,
      action: () => { void Promise.resolve().then(run).catch(error => showToast(String(error))); },
    });
    const create = (parentId: string | null) => setFolderModal({ open: true, parentId });
    const target = node ?? (currentFolder ? findFolderNode(currentFolder, folders)?.node : null);
    const openDirectory = () => {
      if (!snapshot) return;
      return vaultApi.openInDefaultApp(snapshot.rootPath + (target ? "/" + target.relativePath : ""));
    };
    const refresh = item("刷新素材库", async () => {
      if (desktop) setSnapshot(await vaultApi.rescanLibrary());
    });
    const actions = node ? [
      item("新建子文件夹...", () => create(node.id)),
      item("新建同级文件夹...", () => create(node.parentId ?? null)),
      item("导入文件到此文件夹...", () => handleImportFiles(node.id)),
      item("在资源管理器打开", openDirectory),
      item("删除文件夹", async () => {
        if (!desktop || !await confirm(
          "确定删除「" + node.name + "」及全部内容？本地和云端将按各自的删除设置处理。",
          { title: "删除文件夹", kind: "warning" })) return;
        const next = await vaultApi.deleteFolder(node.id);
        setSnapshot(next);
        const deletedFolders = new Set(collectSubtreeIds(node).map(id => "folder:" + id));
        setActiveNav(nav => deletedFolders.has(nav) ? "all" : nav);
        setSelectedIds(ids => ids.filter(id => next.assets.some(a => a.id === id)));
        setExpandedId(id => next.assets.some(a => a.id === id) ? id : null);
      }, true),
    ] : canvas ? [
      item("导入文件...", () => handleImportFiles()),
      item("新建文件夹...", () => create(currentFolder)),
      refresh,
      item("在资源管理器打开当前目录", openDirectory),
      item("存储路径设置...", () => setSettingsTab("storage")),
    ] : [item("新建文件夹...", () => create(null)), refresh];
    setContextMenu({ x: e.clientX, y: e.clientY, actions });
  };


  useEffect(() => {
    if (settingsTab) { setExternalDrop(null); return; }
    const hit = (x: number, y: number) => document.elementFromPoint(x, y)
      ?.closest<HTMLElement>("[data-drop-folder-id]")?.dataset.dropFolderId ?? "canvas";
    const leave = () => setExternalDrop(null);
    if (isTauriEnv()) {
      let disposed = false;
      const off = getCurrentWebview().onDragDropEvent(({ payload }) => {
        if (disposed) return;
        if (payload.type === "leave") return leave();
        const ratio = window.devicePixelRatio || 1;
        const folder = hit(payload.position.x / ratio, payload.position.y / ratio);
        if (payload.type === "drop") {
          leave();
          void importPaths(payload.paths, folder === "canvas" ? currentFolder : folder || null);
        } else {
          setExternalDrop(folder);
        }
      });
      off.catch(e => showToast(String(e)));
      return () => { disposed = true; void off.then(stop => stop()).catch(() => {}); };
    }
    const over = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes("Files")) return;
      e.preventDefault();
      setExternalDrop(hit(e.clientX, e.clientY));
    };
    const drop = (e: DragEvent) => {
      e.preventDefault();
      leave();
      showToast("请在桌面端导入本地文件");
    };
    const exit = (e: DragEvent) => { if (!e.relatedTarget) leave(); };
    window.addEventListener("dragover", over);
    window.addEventListener("dragleave", exit);
    window.addEventListener("drop", drop);
    return () => {
      window.removeEventListener("dragover", over);
      window.removeEventListener("dragleave", exit);
      window.removeEventListener("drop", drop);
    };
  }, [currentFolder, importPaths, showToast, settingsTab]);

  const settingsLocked = switching || downloadingUpdate;
  useEffect(() => {
    if (!desktop || !settingsLocked) return;
    const listener = desktop.onCloseRequested(event => event.preventDefault());
    return () => { void listener.then(stop => stop()); };
  }, [settingsLocked]);
  useEffect(() => {
    if (settingsTab === "updates" && !updateResult && !checkingUpdate && !updateError) {
      void runUpdateCheck();
    }
  }, [settingsTab, updateResult, checkingUpdate, updateError, runUpdateCheck]);

  const handleSwitchVault = async (dir: string, migrate: boolean) => {
    if (!snapshot) throw new Error("库尚未初始化");
    setSwitching(true);
    const next = await vaultApi.switchVaultDirectory(dir, migrate, snapshot).finally(() => setSwitching(false));
    setFilterTag("");
    setSnapshot(next);
    setActiveNav("all");
    setExpandedId(null);
    setSelectedIds(next.assets[0] ? [next.assets[0].id] : []);
    showToast("已切换资产库");
  };

  // ---------- Video Frame & Context Menu Helpers ----------
  const handleSetVideoCover = async () => {
    if (!expandedAsset) return;
    const dataUrl = videoCaptureRef.current?.();
    if (!dataUrl) {
      showToast("无法截取当前视频画面");
      return;
    }
    if (!isTauriEnv()) {
      showToast("✓ 已设置当前画面为视频封面");
      return;
    }
    try {
      const next = await vaultApi.saveVideoCover(expandedAsset.id, dataUrl);
      setSnapshot(next);
      showToast("✓ 已设置当前画面为视频封面");
    } catch (err) {
      showToast(`设置封面失败：${String(err)}`);
    }
  };

  const handleCopyFrame = async () => {
    const dataUrl = videoCaptureRef.current?.();
    if (!dataUrl) return;
    try {
      const blob = await (await fetch(dataUrl)).blob();
      await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
      showToast("✓ 已拷贝当前画面到剪贴板");
    } catch {
      showToast("拷贝画面失败");
    }
  };

  const handleSaveFrame = async () => {
    if (!expandedAsset) return;
    const dataUrl = videoCaptureRef.current?.();
    if (!dataUrl) return;
    const savePath = await vaultApi.pickSaveFramePath(`${expandedAsset.name}_frame.png`);
    if (!savePath) return;
    try {
      await vaultApi.saveCapturedFrame(dataUrl, savePath);
      showToast("✓ 已保存当前画面");
    } catch (err) {
      showToast(`保存失败：${String(err)}`);
    }
  };

  const copyImage = useCallback(async (a: Asset) => {
    try {
      await vaultApi.copyImageToClipboard(a.absPath);
      showToast("✓ 已复制原图到剪贴板");
    } catch (err) {
      showToast(`复制图片失败：${String(err)}`);
    }
  }, [showToast]);

  const studio = useStudio(snapshot?.rootPath, assets, selectedAssets, setContextMenu, () => {
    setExpandedId(null);
  }, showToast);

  // ---------- Keyboard Shortcuts ----------
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (studio.busy || contextMenu) return;
      if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        if (!settingsTab) {
          setContextMenu(null);
          if (activeNav === "discover") document.getElementById("cg-search")?.focus();
          searchInputRef.current?.focus();
          searchInputRef.current?.select();
        }
        return;
      }
      if (settingsTab) {
        if (e.key === "Escape" && !settingsLocked) setSettingsTab(null);
        return;
      }
      if (activeNav === "discover" && !studio.board) return;
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "u") {
        e.preventDefault();
        setSettingsTab("updates");
        return;
      }
      const tag = (e.target as HTMLElement)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;

      if ((e.target as HTMLElement)?.isContentEditable) return;
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && !e.altKey && e.key.toLowerCase() === "c"
          && selectedAssets.length === 1 && selectedAssets[0].fileType === "image") {
        e.preventDefault();
        if (!e.repeat) void copyImage(selectedAssets[0]);
        return;
      }
      if (e.key === "Escape" && expandedId) {
        setExpandedId(null);
      } else if (e.key === "ArrowRight" && expandedId && visibleAssets.length > 0) {
        const idx = visibleAssets.findIndex((a) => a.id === expandedId);
        const next = visibleAssets[(idx + 1) % visibleAssets.length];
        setExpandedId(next.id);
        setSelectedIds([next.id]);
      } else if (e.key === "ArrowLeft" && expandedId && visibleAssets.length > 0) {
        const idx = visibleAssets.findIndex((a) => a.id === expandedId);
        const prev = visibleAssets[(idx - 1 + visibleAssets.length) % visibleAssets.length];
        setExpandedId(prev.id);
        setSelectedIds([prev.id]);
      } else if (e.code === "Space" && expandedAsset?.fileType !== "video" && selectedIds.length === 1) {
        e.preventDefault();
        setExpandedId((cur) => (cur ? null : selectedIds[0]));
      } else if ((e.key === "Delete" || e.key === "Backspace") && !expandedId && selectedIds.length > 0) {
        handleDeleteAssets(selectedIds);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r" && selectedIds.length === 1) {
        e.preventDefault();
        setInspectorOpen(true);
        setRenameTrigger((n) => n + 1);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeNav, studio.board, studio.busy, contextMenu, expandedAsset, expandedId, selectedIds, selectedAssets, visibleAssets, settingsTab, settingsLocked, copyImage]);

  // Breadcrumb parts
  const breadcrumbParts = useMemo(() => {
    if (activeNav === "discover") return ["CG 探索"];
    if (activeNav === "uncategorized") return ["未分类"];
    if (activeNav === "all") return ["全部"];
    if (activeNav.startsWith("type:")) {
      const label = FILE_TYPES.find((t) => t.id === activeNav.slice(5))?.label ?? "类型";
      return [label];
    }
    if (activeNav.startsWith("folder:")) {
      return getFolderPathParts(activeNav.slice(7), folders);
    }
    return ["全部"];
  }, [activeNav, folders]);

  const layoutLabels = { waterfall: "大缩略图", grid: "小缩略图", list: "列表" };

  const iconButton = "relative w-7 h-7 rounded-md border grid place-items-center transition-colors";
  const discovering = activeNav === "discover" && !studio.board;
  const statusDot = <span className="absolute -right-0.5 -top-0.5 size-1.5 rounded-full bg-sky-400" />;
  const hasFilters = Boolean(filterTag || filterFormat || filterRating > 0);

  return (
    <div className={`h-screen w-screen flex flex-col bg-[#16161a] text-zinc-100 overflow-hidden ${desktop && !maximized ? "border border-white/10" : ""}`}>
      <div className="contents" inert={!!settingsTab}>
      {/* Unified Eagle-Style Top Toolbar (44px) */}
      <header data-tauri-drag-region className="h-11 border-b border-white/8 bg-[#1d1d22] flex shrink-0 select-none">
        <div data-tauri-drag-region className={`flex items-center justify-between gap-2 px-2 shrink-0 border-r border-white/8 ${sidebarOpen ? "w-[228px]" : ""}`}>
          <FolioLogo className="size-6 pointer-events-none" />
        </div>
        <div data-tauri-drag-region className="flex-1 min-w-0 flex items-center justify-between gap-2 px-3">
          <div data-tauri-drag-region className="flex min-w-0 items-center gap-1.5 text-xs">
            <span data-tauri-drag-region className="truncate font-medium" title={studio.board?.name ?? breadcrumbParts.join(" / ")}>{studio.board?.name ?? breadcrumbParts.join(" / ")}</span>
            {!discovering && !studio.board && <span data-tauri-drag-region className="font-mono text-zinc-500 shrink-0">({visibleAssets.length})</span>}
          </div>

          <div data-tauri-drag-region className="flex items-center gap-1.5 shrink-0">
            {!discovering && !studio.board && <>
            {/* Layout mode: Waterfall / Grid / List */}
            <div className="h-7 inline-flex items-center p-0.5 rounded-md bg-[#16161a] border border-white/10">
              {(["waterfall", "grid", "list"] as LayoutMode[]).map((m) => (
                <button
                  key={m}
                  type="button"
                  onClick={() => setLayout(m)}
                  title={layoutLabels[m]}
                  aria-label={layoutLabels[m]}
                  aria-pressed={layout === m}
                  className={`px-1.5 py-1 rounded transition-colors ${
                    layout === m ? "bg-white/12 text-white" : "text-zinc-500 hover:text-zinc-200"
                  }`}
                >
                  <svg aria-hidden="true" className="size-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7">
                    {m === "waterfall" && (
                      <>
                        <rect x="2" y="3" width="8" height="18" rx="1.5" />
                        <rect x="14" y="3" width="8" height="13" rx="1.5" />
                      </>
                    )}
                    {m === "grid" && Array.from({ length: 9 }, (_, i) => (
                      <rect key={i} x={3 + (i % 3) * 7} y={3 + Math.floor(i / 3) * 7} width="4" height="4" rx="0.7" />
                    ))}
                    {m === "list" && (
                      <>
                        <rect x="2" y="4" width="6" height="6" rx="1" />
                        <rect x="2" y="14" width="6" height="6" rx="1" />
                        <path d="M12 7h10M12 17h10" strokeLinecap="round" />
                      </>
                    )}
                  </svg>
                </button>
              ))}
            </div>

            {/* Collapsible Filter Funnel */}
            <button
              type="button"
              onClick={() => setFilterOpen((v) => !v)}
              title="筛选" aria-expanded={filterOpen}
              className={`${iconButton} ${
                filterOpen || hasFilters
                  ? "bg-sky-500/15 border-sky-500/60 text-sky-300"
                  : "bg-[#16161a] border-white/10 text-zinc-400 hover:text-zinc-100"
              }`}
            >
              <svg className="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.9">
                <polygon points="22 3 2 3 10 12.46 10 19 14 21 14 12.46 22 3" />
              </svg>
              {(filterOpen || hasFilters) && statusDot}
            </button>

            {/* Search */}
            <div className="relative">
              <svg
                className="w-3.5 h-3.5 absolute left-2.5 top-1/2 -translate-y-1/2 text-zinc-500 pointer-events-none"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2"
              >
                <circle cx="11" cy="11" r="7" />
                <path d="m20 20-3.5-3.5" strokeLinecap="round" />
              </svg>
              <input
                type="text"
                ref={searchInputRef}
                value={search}
                onChange={(e) => { setSearch(e.target.value); setExpandedId(null); }}
                placeholder="搜索文件名 / 拼音 / #标签"
                className="w-44 lg:w-52 h-7 pl-7 pr-2.5 rounded-md bg-[#16161a] border border-white/10 text-xs text-zinc-100 placeholder:text-zinc-500 focus:outline-none focus:border-sky-500"
              />
            </div>

            </>}
            <button title={syncing ? "设置 · Google Drive 同步中" : "设置"}
              onClick={() => setSettingsTab(updateResult?.hasUpdate ? "updates" : "drive")}
              className={iconButton + " bg-[#16161a] border-white/10 text-zinc-400 hover:text-zinc-100"}>
              <svg className="size-4" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinejoin="round">
                <path d="M10 2h4l.5 2.3 2 .9 2-1.3 2.6 2.6-1.3 2 .9 2 2.3.5v3l-2.3.5-.9 2 1.3 2-2.6 2.6-2-1.3-2 .9L14 23h-4l-.5-2.3-2-.9-2 1.3-2.6-2.6 1.3-2-.9-2L1 14v-3l2.3-.5.9-2-1.3-2 2.6-2.6 2 1.3 2-.9Z" transform="translate(0 -.5)" />
                <circle cx="12" cy="12" r="3.2" />
              </svg>
              {updateResult?.hasUpdate && statusDot}
            </button>
          </div>
        </div>
        <div data-tauri-drag-region className={`h-full flex items-center justify-end shrink-0 ${inspectorOpen ? "w-[268px] border-l border-white/8" : ""}`}>
          {desktop && <div className="flex h-[43px] border-l border-white/10 text-zinc-300 [&>button]:grid [&>button]:w-10 [&>button]:place-items-center">
            <button title="最小化" className="hover:bg-white/10" onClick={() => desktop.minimize()}>
              <svg width="10" height="10"><path stroke="currentColor" d="M0 5.5h10" /></svg>
            </button>
            <button title={maximized ? "还原" : "最大化"} className="hover:bg-white/10" onClick={() => desktop.toggleMaximize()}>
              <svg width="12" height="12" fill="none" stroke="currentColor">
                <path d={maximized ? "M1.5 3.5h7v7h-7z M3.5 3V1.5h7v7H9" : "M1.5 1.5h9v9h-9z"} />
              </svg>
            </button>
            <button title="关闭" disabled={downloadingUpdate} className="hover:bg-[#e81123] hover:text-white" onClick={() => desktop.close()}>
              <svg width="12" height="12"><path stroke="currentColor" d="M1 1l10 10M11 1L1 11" /></svg>
            </button>
          </div>}
        </div>
      </header>

      {/* Collapsible Filter Strip */}
      {!discovering && !studio.board && filterOpen && (
        <div className="px-3.5 py-2 border-b border-white/8 bg-[#19191e] flex flex-wrap items-center gap-x-4 gap-y-2 text-xs shrink-0">
          <div className="flex items-center gap-1.5 flex-wrap">
            <span className="text-zinc-500">格式</span>
            {FILTER_FORMATS.map((fmt) => (
              <button
                key={fmt}
                type="button"
                onClick={() => setFilterFormat((cur) => (cur === fmt ? "" : fmt))}
                className={`inline-flex items-center gap-1 px-1.5 py-0.5 rounded font-mono border ${
                  filterFormat === fmt
                    ? "bg-sky-500/20 border-sky-400 text-sky-200"
                    : "bg-white/4 border-white/10 text-zinc-400 hover:text-zinc-100"
                }`}
              >
                <span
                  className="w-1.5 h-1.5 rounded-full"
                  style={{ background: FORMAT_ACCENT[fmt] ?? "#94a3b8" }}
                />
                {fmt}
              </button>
            ))}
          </div>

          <div className="flex items-center gap-1">
            <span className="text-zinc-500 mr-1">评分</span>
            {[1, 2, 3, 4, 5].map((n) => (
              <button
                key={n}
                type="button"
                onClick={() => setFilterRating((cur) => (cur === n ? 0 : n))}
                className={`text-sm leading-none ${
                  n <= filterRating ? "text-amber-400" : "text-zinc-600 hover:text-zinc-300"
                }`}
              >
                ★
              </button>
            ))}
          </div>

          {popularTags.length > 0 && <div className="w-full flex flex-wrap items-center gap-1.5">
            <span className="text-zinc-500">标签</span>
            {popularTags.map(tag => (
              <button key={tag} title={tag} aria-pressed={filterTag === tag}
                onClick={() => { setFilterTag(prev => prev === tag ? "" : tag); setExpandedId(null); }}
                className="max-w-36 truncate px-2 py-1 rounded-md bg-white/5 hover:bg-white/10 aria-pressed:bg-sky-500/20 aria-pressed:text-sky-300">
                {tag}
              </button>
            ))}
          </div>}
          {hasFilters && (
            <button
              type="button"
              onClick={() => {
                setFilterTag("");
                setFilterFormat("");
                setFilterRating(0);
              }}
              className="ml-auto text-sky-400 hover:underline"
            >
              重置
            </button>
          )}
        </div>
      )}

      {/* Main 3-Pane Body (Left Sidebar & Right Drawer ALWAYS stay visible when center canvas expands!) */}
      <div className="flex-1 flex min-h-0 overflow-hidden">
        {sidebarOpen && (
          <Sidebar
            boards={studio.sidebar}
            folders={folders}
            assets={assets}
            activeNav={activeNav}
            draggingAssetIds={draggingIds}
            hoverDropFolderId={externalDrop ?? hoverDropFolderId}
            onSelectNav={(nav) => {
              studio.exit();
              setActiveNav(nav);
              if (nav === "discover") setSelectedIds([]);
              setExpandedId(null);
            }}
            onOpenNewFolder={(parentId) => setFolderModal({ open: true, parentId })}
            onDropOnFolder={(folderId, assetIds) => handleMoveAssets(assetIds, folderId)}
            onHoverDropFolder={setHoverDropFolderId}
            onFolderMenu={(e, node) => openMenu(e, false, node)}
          />
        )}

        {/* Center Canvas: Either In-Canvas Expanded Preview OR Asset Waterfall / Grid / List */}
        <section className="relative flex flex-1 min-h-0 min-w-0">
          {(["left", "right"] as const).map((side) => {
            if (discovering && side === "right") return null;
            const left = side === "left";
            const open = left ? sidebarOpen : inspectorOpen;
            const toggle = left ? setSidebarOpen : setInspectorOpen;
            const label = (open ? "收起" : "展开") + (left ? "左侧栏" : "右侧信息栏");
            const dragging = draggingIds.length > 0 || externalDrop !== null;
            return (
              <button key={side} type="button" title={label} aria-label={label}
                disabled={dragging} onClick={() => toggle((value) => !value)}
                className={`group absolute top-1/2 -translate-y-1/2 z-30 flex items-center h-28 w-7 opacity-0 transition-opacity duration-150
                  ${left ? "left-0 justify-start" : "right-0 justify-end"}
                  ${dragging ? "pointer-events-none invisible" : "hover:opacity-100 focus-visible:opacity-100"}`}>
                <span className={`grid h-16 w-2.5 place-items-center border-y border-white/8 bg-[#1d1d22] text-zinc-500 transition-colors group-hover:border-white/15 group-hover:bg-[#24242b] group-hover:text-zinc-200
                  ${left ? "-ml-px rounded-r-md border-r" : "-mr-px rounded-l-md border-l"}`}>
                  <svg aria-hidden="true" width="10" height="10" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6">
                    <path d={left === open ? "M10 3 5 8l5 5" : "M6 3l5 5-5 5"} />
                  </svg>
                </span>
              </button>
            );
          })}
        {externalDrop !== null && (
          <div className={`pointer-events-none absolute inset-0 z-20 ${externalDrop !== "canvas" ? "" : "ring-1 ring-inset ring-sky-400/80"}`}>
            <span className="absolute top-3 left-3 bg-[#20344a] border border-sky-400/40 rounded-lg text-xs text-sky-100 px-3 py-1.5 shadow-lg">
              松手导入到{externalDrop === "" ? "根目录" : externalDrop !== "canvas" ? "该文件夹" : currentFolder ? "当前目录" : "根目录"}
            </span>
          </div>
        )}
        <JobProgress />
        {studio.overlay}
        {studio.center ?? (discovering ? <DiscoverView key={snapshot?.rootPath} folders={folders} settingsOpen={!!settingsTab} toast={showToast}/> : expandedAsset ? (
          <InCanvasViewer
            key={expandedAsset.id}
            menuOpen={!!contextMenu}
            asset={expandedAsset}
            onSummary={setSummary}
            onBack={() => setExpandedId(null)}
            onPrev={() => {
              const idx = visibleAssets.findIndex((a) => a.id === expandedAsset.id);
              if (idx >= 0 && visibleAssets.length > 0) {
                const prev = visibleAssets[(idx - 1 + visibleAssets.length) % visibleAssets.length];
                setExpandedId(prev.id);
                setSelectedIds([prev.id]);
              }
            }}
            onNext={() => {
              const idx = visibleAssets.findIndex((a) => a.id === expandedAsset.id);
              if (idx >= 0 && visibleAssets.length > 0) {
                const next = visibleAssets[(idx + 1) % visibleAssets.length];
                setExpandedId(next.id);
                setSelectedIds([next.id]);
              }
            }}
            onOpenDefault={(a) => vaultApi.openInDefaultApp(a.absPath)}
            onStartPointerDrag={handleStartPointerDrag}
            onContextMenu={(e, a, hasLiveVideoFrame) =>
              setContextMenu({ x: e.clientX, y: e.clientY, asset: a, hasLiveVideoFrame })
            }
            onRegisterVideoCapture={(fn) => {
              videoCaptureRef.current = fn;
            }}
          />
        ) : (
          <main
            onDoubleClick={e => { if (blankCanvas(e)) void handleImportFiles(); }}
            onContextMenu={e => { if (blankCanvas(e)) openMenu(e, true); }}
            className="flex-1 bg-[#16161a] overflow-y-auto p-3.5 min-w-0">
            {visibleAssets.length === 0 ? (
              <div className="h-full flex flex-col items-center justify-center gap-3 text-xs text-zinc-500">
                拖入文件或双击空白处导入
              </div>
            ) : layout === "list" ? (
              <div className="divide-y divide-white/6 border border-white/8 rounded-xl bg-[#1d1d22] overflow-hidden text-xs">
                {visibleAssets.map((a) => {
                  const isSel = selectedIds.includes(a.id);
                  const accent = FORMAT_ACCENT[a.format] ?? "#94a3b8";
                  const spec = a.durationSec ? formatDuration(a.durationSec)
                    : a.width && a.height ? `${a.width} × ${a.height}` : null;
                  return (
                    <div
                      key={a.id} data-asset
                      onMouseDown={(e) =>
                        handleStartPointerDrag(e, isSel ? selectedIds : [a.id])
                      }
                      onClick={(e) => {
                        if (didDragRef.current) return;
                        if (e.metaKey || e.ctrlKey) {
                          setSelectedIds((prev) =>
                            prev.includes(a.id) ? prev.filter((x) => x !== a.id) : [...prev, a.id],
                          );
                          return;
                        }
                        const already = selectedIds.length === 1 && selectedIds[0] === a.id;
                        setSelectedIds([a.id]);
                        if (a.fileType !== "image" || already) setExpandedId(a.id);
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        if (!isSel) setSelectedIds([a.id]);
                        setContextMenu({ x: e.clientX, y: e.clientY, asset: a });
                      }}
                      className={`flex items-center justify-between gap-3 px-3 py-1.5 cursor-grab active:cursor-grabbing transition-colors ${
                        isSel ? "bg-sky-500/15 text-white" : "hover:bg-white/4 text-zinc-200"
                      }`}
                    >
                      <div className="flex items-center gap-2.5 min-w-0 flex-1">
                        <div className="w-11 h-8 rounded-md overflow-hidden shrink-0 ring-1 ring-white/10 bg-[#16161a]">
                          <AssetThumbnail asset={a} mini />
                        </div>
                        {a.pinned && <span className="text-amber-400">★</span>}
                        <span className="truncate font-medium">{a.name}</span>
                      </div>
                      {spec && <span className="text-[11px] text-zinc-500 shrink-0">{spec}</span>}
                      <span className="h-7 inline-flex items-center gap-1 px-1.5 py-0.5 rounded bg-white/5 border border-white/10 font-mono shrink-0">
                        <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
                        {a.format}
                      </span>
                      <span className="font-mono text-zinc-500 w-16 text-right shrink-0">
                        {formatBytes(a.sizeBytes)}
                      </span>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className={layout === "waterfall"
                ? "masonry-wrap columns-1 sm:columns-2 lg:columns-3 2xl:columns-4"
                : "grid grid-cols-3 sm:grid-cols-4 md:grid-cols-5 lg:grid-cols-6 xl:grid-cols-7 2xl:grid-cols-8 gap-2.5"}>
                {visibleAssets.map((a) => {
                  const isSel = selectedIds.includes(a.id);
                  const aspect =
                    layout === "waterfall" && a.width && a.height
                      ? `${a.width} / ${a.height}`
                      : layout === "waterfall" && a.fileType === "video"
                        ? "16 / 9"
                        : "4 / 3";

                  return (
                    <div
                      key={a.id} data-asset
                      onMouseDown={(e) =>
                        handleStartPointerDrag(e, isSel ? selectedIds : [a.id])
                      }
                      onClick={(e) => {
                        if (didDragRef.current) return;
                        if (e.metaKey || e.ctrlKey) {
                          setSelectedIds((prev) =>
                            prev.includes(a.id) ? prev.filter((x) => x !== a.id) : [...prev, a.id],
                          );
                          return;
                        }
                        const already = selectedIds.length === 1 && selectedIds[0] === a.id;
                        setSelectedIds([a.id]);
                        // Single-click video/doc/3d/audio -> immediately expand in center canvas!
                        if (a.fileType !== "image" || already) {
                          setExpandedId(a.id);
                        }
                      }}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        if (!isSel) setSelectedIds([a.id]);
                        setContextMenu({ x: e.clientX, y: e.clientY, asset: a });
                      }}
                      className={`${layout === "waterfall" ? "masonry-tile" : ""} group cursor-grab active:cursor-grabbing select-none`}
                    >
                      <div
                        style={{ aspectRatio: aspect }}
                        className={`relative rounded-lg overflow-hidden transition-all ${
                          isSel
                            ? "ring-2 ring-sky-400"
                            : "ring-1 ring-white/10 group-hover:ring-white/25"
                        }`}
                      >
                        <AssetThumbnail asset={a} compact={layout === "grid"} />
                        {a.pinned && (
                          <span className="absolute top-1.5 left-1.5 px-1.5 py-0.5 rounded bg-black/65 text-amber-400 text-[10px]">
                            置顶
                          </span>
                        )}
                      </div>
                      <div className={layout === "grid" ? "pt-1 text-center" : "pt-1.5 px-0.5 text-center space-y-0.5"}>
                        <div
                          className={`text-xs truncate ${
                            isSel ? "text-sky-300 font-medium" : "text-zinc-200"
                          }`}
                        >
                          {a.name}
                        </div>
                        {layout === "waterfall" && (
                          <div className="text-[11px] font-mono text-zinc-500">
                            {a.width && a.height
                              ? `${a.width} × ${a.height}`
                              : `${a.format} · ${formatBytes(a.sizeBytes)}`}
                          </div>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </main>
        ))}

        </section>
        {inspectorOpen && !discovering && (
          <InspectorDrawer
            boardMode={!!studio.board}
            onTagSearch={tag => {
              const query = /\s/.test(tag) ? '#"' + tag + '"' : '#' + tag;
              setSearch(prev => prev === query ? "" : query);
              setExpandedId(null);
            }}
            summary={summary}
            selectedAssets={studio.board ? studio.boardAssets : selectedAssets}
            folders={folders}
            driveConfig={driveConfig}
            vaultRoot={snapshot?.rootPath ?? ""}
            renameTrigger={renameTrigger}
            onExpandAsset={(a) => {
              if (studio.board) {
                studio.exit();
                setActiveNav("all");
                setSearch("");
                setFilterTag("");
                setFilterFormat("");
                setFilterRating(0);
                setSelectedIds([a.id]);
              }
              setExpandedId(a.id);
            }}
            onUpdateMeta={handleUpdateMeta}
            onMoveAssets={handleMoveAssets}
            onDeleteAssets={handleDeleteAssets}
          />
        )}
      </div>

      {/* Floating Drag Ghost Pill (inside window) */}
      {draggingIds.length > 0 && dragCursor && (
        <div
          style={{ left: dragCursor.x + 14, top: dragCursor.y + 14 }}
          className="fixed z-50 pointer-events-none px-2.5 py-1 rounded-lg bg-sky-500 text-zinc-950 text-xs font-semibold shadow-xl"
        >
          {hoverDropFolderId === "" ? "移回未分类" : hoverDropFolderId
            ? `移入分类 (${draggingIds.length})`
            : `拖出原文件 (${draggingIds.length})`}
        </div>
      )}

      {/* Searchable Eagle-Style Context Menu */}
      <ContextMenu
        onCompare={studio.choose}
        onBoard={studio.send}
        menu={contextMenu}
        folders={folders}
        onClose={() => setContextMenu(null)}
        onSetVideoCover={handleSetVideoCover}
        onCopyFrame={handleCopyFrame}
        onSaveFrame={handleSaveFrame}
        onOpenDefault={(a) => vaultApi.openInDefaultApp(a.absPath)}
        onRevealExplorer={(a) => vaultApi.revealInExplorer(a.absPath)}
        onMoveToFolder={(aid, fid) => handleMoveAssets([aid], fid)}
        onTogglePin={(a) => handleUpdateMeta({ assetId: a.id, pinned: !a.pinned })}
        onSetFolderCover={async (a) => {
          if (!a.folderId) {
            showToast("请先将该文件移入文件夹");
            return;
          }
          if (isTauriEnv()) {
            const next = await vaultApi.setFolderCover(a.folderId, a.id);
            setSnapshot(next);
          }
          showToast("✓ 已设为文件夹封面");
        }}
        onRename={(a) => {
          setSelectedIds([a.id]);
          setInspectorOpen(true);
          setRenameTrigger((n) => n + 1);
        }}
        onCopyImage={copyImage}
        onCopyFile={async (a) => {
          await vaultApi.copyFileToClipboard([a.absPath]);
          showToast(`✓ 已复制原文件：${a.name}`);
        }}
        onCopyPath={async (a) => {
          await navigator.clipboard.writeText(a.absPath);
          showToast("✓ 已复制文件路径");
        }}
        onDelete={(a) => handleDeleteAssets([a.id])}
      />

      {/* New Folder / Subfolder Modal */}
      <NewFolderModal
        open={folderModal.open}
        parentId={folderModal.parentId}
        folders={folders}
        vaultRoot={snapshot?.rootPath ?? ""}
        driveRootName={driveConfig.rootFolderName}
        onClose={() => setFolderModal({ open: false, parentId: null })}
        onConfirm={handleCreateFolder}
      />

      </div>
      {settingsTab && <SettingsModal tab={settingsTab} locked={settingsLocked}
        hasUpdate={!!updateResult?.hasUpdate} onTab={setSettingsTab} onClose={() => setSettingsTab(null)}>
        {settingsTab === "network" && <NetworkSettings toast={showToast}/>}
        {settingsTab === "storage" && <VaultSettingsModal root={snapshot?.rootPath ?? ""}
          onSwitch={handleSwitchVault} onClose={() => setSettingsTab(null)} />}
        <DriveSyncModal
          oauthError={oauthError}
          clearOAuthError={() => setOAuthError("")}
          onStorage={() => setSettingsTab("storage")}
          onDisconnect={async () => {
            try {
              setSnapshot(await vaultApi.disconnectGoogleDrive());
            } catch (err) { showToast(String(err)); }
          }}
          open={settingsTab === "drive"}
          config={driveConfig}
          logs={snapshot?.syncLogs ?? []}
          vaultRoot={snapshot?.rootPath ?? ""}
          syncing={syncing}
          onUpdateConfig={async (cfg) => {
            if (!isTauriEnv()) {
              setSnapshot((prev) => (prev ? { ...prev, driveConfig: cfg } : prev));
              return;
            }
            try { setSnapshot(await vaultApi.updateDriveConfig(cfg)); }
            catch (err) { showToast(String(err)); }
          }}
          onConnectOAuth={async (cid, csec, rootName) => {
            if (!isTauriEnv()) {
              setOAuthError("请在 Tauri 桌面端中完成 Google Drive 授权");
              return;
            }
            setSyncing(true);
            try {
              const next = await vaultApi.startGoogleOAuth(cid, csec, rootName);
              setSnapshot(next);
              showToast("✓ 已连接 Google Drive");
            } catch (err) {
              setOAuthError(String(err));
              try {
                setSnapshot(await vaultApi.getLibrary());
              } catch (refreshError) {
                showToast(`同步动态刷新失败：${String(refreshError)}`);
              }
            } finally {
              setSyncing(false);
            }
          }}
          onSyncNow={async () => {
            if (!isTauriEnv()) {
              showToast("演示模式：桌面端运行可执行真实 Drive 同步");
              return;
            }
            setSyncing(true);
            try {
              const next = await vaultApi.syncDriveNow();
              setSnapshot(next);
              showToast("✓ Google Drive 同步完成");
            } catch (err) {
              showToast(`同步失败：${String(err)}`);
            } finally {
              setSyncing(false);
            }
          }}
        />

        {/* Check for Updates Modal */}
        <UpdateModal
          open={settingsTab === "updates"}
          currentVersion={appVersion}
          checking={checkingUpdate}
          downloading={downloadingUpdate}
          error={updateError}
          result={updateResult}
          progress={updateProgress}
          onCheckAgain={() => runUpdateCheck(false)}
          onOpenReleasePage={(url) => {
            if (isTauriEnv()) {
              vaultApi.openInDefaultApp(url).catch(() => {});
            } else {
              window.open(url, "_blank", "noopener,noreferrer");
            }
          }}
          onInstallUpdate={async () => {
            if (downloadingUpdate || checkingUpdate || !updateResult?.hasUpdate || !updateResult.downloadUrl || !updateResult.assetName) return;
            if (!isTauriEnv()) {
              setUpdateError("请在 Folio 桌面应用内升级");
              return;
            }
            setDownloadingUpdate(true);
            setUpdateProgress({ stage: "downloading", downloaded: 0, total: updateResult.assetSize ?? 0, percent: 0 });
            setUpdateError(null);
            try {
              await vaultApi.downloadAndInstallUpdate(
                updateResult.downloadUrl,
                updateResult.assetName,
              );
              if (!updateResult.assetName.toLowerCase().endsWith("-setup.exe")) setDownloadingUpdate(false);
            } catch (err) {
              setUpdateError(String(err));
              setDownloadingUpdate(false);
            }
          }}
        />
      </SettingsModal>}
      {/* Subtle Toast */}
      {toast && (
        <div className="fixed bottom-4 right-4 z-50 px-3.5 py-2 rounded-xl bg-[#222229] border border-sky-500/60 shadow-2xl text-xs text-zinc-100">
          {toast.startsWith("发现新版本") ? (
            <button disabled={settingsLocked} onClick={() => { setToast(null); setSettingsTab("updates"); }}>{toast}</button>
          ) : toast}
        </div>
      )}
    </div>
  );
}
