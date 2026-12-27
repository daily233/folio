import { createPortal } from "react-dom";
import { matchesPinyinFields, matchesPinyinText } from "../lib/pinyinSearch";
import React, { useEffect, useMemo, useRef, useState } from "react";
import { flattenFolders } from "../lib/folderTree";
import type { Asset, FolderNode } from "../types/vault";

export type ContextMenuState = { x: number; y: number } & (
  | { asset: Asset; hasLiveVideoFrame?: boolean; actions?: never }
  | { actions: MenuItemDef[]; asset?: never }
);

interface ContextMenuProps {
  onCompare: (a: Asset) => void;
  onBoard: (a: Asset) => void;
  menu: ContextMenuState | null;
  folders: FolderNode[];
  onClose: () => void;
  onSetVideoCover?: () => void;
  onCopyFrame?: () => void;
  onSaveFrame?: () => void;
  onOpenDefault: (asset: Asset) => void;
  onRevealExplorer: (asset: Asset) => void;
  onMoveToFolder: (assetId: string, folderId: string) => void;
  onTogglePin: (asset: Asset) => void;
  onSetFolderCover: (asset: Asset) => void;
  onRename: (asset: Asset) => void;
  onCopyImage: (asset: Asset) => void;
  onCopyFile: (asset: Asset) => void;
  onCopyPath: (asset: Asset) => void;
  onDelete: (asset: Asset) => void;
}

interface MenuItemDef {
  id: string;
  label: string;
  shortcut?: string;
  group: number;
  danger?: boolean;
  isFolderPicker?: boolean;
  action: () => void;
}

export const ContextMenu: React.FC<ContextMenuProps> = ({
  menu,
  folders,
  onClose,
  onSetVideoCover,
  onCopyFrame,
  onSaveFrame,
  onOpenDefault,
  onRevealExplorer,
  onMoveToFolder,
  onTogglePin,
  onSetFolderCover,
  onRename,
  onCopyImage,
  onCopyFile,
  onCopyPath,
  onDelete, onCompare, onBoard,
}) => {
  const [query, setQuery] = useState("");
  const [pickingFolder, setPickingFolder] = useState(false);
  const inputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (menu) {
      setQuery("");
      setPickingFolder(false);
      setTimeout(() => inputRef.current?.focus(), 10);
    }
  }, [menu]);

  useEffect(() => {
    if (!menu) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, [menu, onClose]);

  const items = useMemo<MenuItemDef[]>(() => {
    if (!menu) return [];
    const matches = (item: MenuItemDef) => matchesPinyinFields([item.label, item.shortcut ?? ""], query);
    if (menu.actions) return menu.actions.filter(matches);
    const a = menu.asset;
    const list: MenuItemDef[] = [];

    if (a.fileType === "image" || a.fileType === "video") {
      list.push(
        { id: "compare", label: a.fileType === "image" ? "对比图片…" : "对比视频…", group: 1, action: () => onCompare(a) },
        { id: "board", label: "添加到画布…", group: 1, action: () => onBoard(a) },
      );
    }
    if (a.fileType === "video" && menu.hasLiveVideoFrame) {
      if (onSetVideoCover) {
        list.push({
          id: "set-cover",
          label: "设置当前画面为视频封面",
          group: 1,
          action: onSetVideoCover,
        });
      }
      if (onCopyFrame) {
        list.push({
          id: "copy-frame",
          label: "拷贝当前画面",
          shortcut: "Shift+C",
          group: 1,
          action: onCopyFrame,
        });
      }
      if (onSaveFrame) {
        list.push({
          id: "save-frame",
          label: "保存当前画面",
          shortcut: "Shift+S",
          group: 1,
          action: onSaveFrame,
        });
      }
    }

    list.push(
      {
        id: "open-default",
        label: "在默认应用打开",
        shortcut: "Shift+Enter",
        group: 2,
        action: () => onOpenDefault(a),
      },
      {
        id: "reveal",
        label: "在文件管理器打开",
        group: 2,
        action: () => onRevealExplorer(a),
      },
      {
        id: "move-folder",
        label: "添加至文件夹...",
        shortcut: "Ctrl+Shift+J",
        group: 3,
        isFolderPicker: true,
        action: () => { setQuery(""); setPickingFolder(true); },
      },
      {
        id: "pin",
        label: a.pinned ? "取消置顶" : "置顶",
        group: 4,
        action: () => onTogglePin(a),
      },
      {
        id: "folder-cover",
        label: "设为文件夹封面",
        shortcut: "Alt+Shift+C",
        group: 4,
        action: () => onSetFolderCover(a),
      },
      {
        id: "rename",
        label: "重命名",
        shortcut: "Ctrl+R",
        group: 5,
        action: () => onRename(a),
      },
      ...(a.fileType === "image" ? [{
        id: "copy-image",
        label: "复制图片",
        shortcut: "Ctrl+Shift+C",
        group: 5,
        action: () => onCopyImage(a),
      }] : []),
      {
        id: "copy-file",
        label: "复制文件",
        shortcut: "Ctrl+C",
        group: 5,
        action: () => onCopyFile(a),
      },
      {
        id: "copy-path",
        label: "复制文件路径",
        shortcut: "Ctrl+Alt+C",
        group: 5,
        action: () => onCopyPath(a),
      },
      {
        id: "delete",
        label: "删除（同步至云端）",
        shortcut: "Delete",
        group: 6,
        danger: true,
        action: () => onDelete(a),
      },
    );

    return list.filter(matches);
  }, [
    menu,
    query,
    onSetVideoCover,
    onCopyFrame,
    onSaveFrame,
    onOpenDefault,
    onRevealExplorer,
    onTogglePin,
    onSetFolderCover,
    onRename,
    onCopyImage,
    onCopyFile,
    onCopyPath,
    onDelete, onCompare, onBoard,
  ]);

  if (!menu) return null;

  const flatFolders = flattenFolders(folders);
  const clampedX = Math.min(menu.x, window.innerWidth - 268);
  const clampedY = Math.min(menu.y, window.innerHeight - (menu.actions ? 72 + menu.actions.length * 32 : 440));

  function dismiss(e: React.MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    onClose();
  }
  return createPortal(
    <>
    <div className="fixed inset-0 z-40" onPointerDown={e => {
      e.preventDefault();
      e.stopPropagation();
    }} onClick={dismiss} onContextMenu={dismiss} onAuxClick={dismiss} />
    <div
      style={{ left: Math.max(8, clampedX), top: Math.max(8, clampedY) }}
      onMouseDown={(e) => e.stopPropagation()}
      className="fixed z-50 w-[256px] rounded-xl bg-[#202026]/95 backdrop-blur-md border border-white/12 shadow-2xl overflow-hidden text-xs text-zinc-200 select-none"
    >
      {/* Top Search Box (Eagle signature searchable context menu) */}
      <div className="p-2 border-b border-white/8">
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
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={pickingFolder ? "搜索目标文件夹..." : "搜索..."}
            className="w-full h-7 pl-7 pr-2 rounded-md bg-white/5 border border-white/8 text-xs text-zinc-100 placeholder:text-zinc-500 focus:outline-none focus:border-sky-500/70"
          />
        </div>
      </div>

      {pickingFolder && menu.asset ? (
        <div className="p-1.5 max-h-64 overflow-y-auto space-y-0.5">
          <button
            type="button"
            onClick={() => { setQuery(""); setPickingFolder(false); }}
            className="w-full px-2.5 py-1.5 rounded-md text-left text-zinc-400 hover:bg-white/8"
          >
            ← 返回菜单
          </button>
          <button
            type="button"
            onClick={() => {
              onMoveToFolder(menu.asset.id, "");
              onClose();
            }}
            className="w-full px-2.5 py-1.5 rounded-md text-left hover:bg-white/10"
          >
            根目录（未分类）
          </button>
          {flatFolders
            .filter((f) => matchesPinyinText(f.name, query))
            .map((f) => (
              <button
                key={f.id}
                type="button"
                onClick={() => {
                  onMoveToFolder(menu.asset.id, f.id);
                  onClose();
                }}
                style={{ paddingLeft: `${10 + f.depth * 14}px` }}
                className="w-full pr-2.5 py-1.5 rounded-md text-left hover:bg-white/10 truncate"
              >
                {f.name}
              </button>
            ))}
        </div>
      ) : (
        <div className="p-1.5 max-h-[380px] overflow-y-auto">
          {items.map((item, idx) => {
            const prevGroup = idx > 0 ? items[idx - 1].group : item.group;
            return (
              <React.Fragment key={item.id}>
                {idx > 0 && item.group !== prevGroup && (
                  <div className="my-1 border-t border-white/8" />
                )}
                <button
                  type="button"
                  onClick={() => {
                    item.action();
                    if (!item.isFolderPicker) onClose();
                  }}
                  className={`w-full flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-md text-left transition-colors ${
                    item.danger
                      ? "text-rose-400 hover:bg-rose-500/15"
                      : "text-zinc-200 hover:bg-white/10"
                  }`}
                >
                  <span className="truncate">{item.label}</span>
                  {item.shortcut && (
                    <span className="text-[11px] font-mono text-zinc-500 shrink-0">
                      {item.shortcut}
                    </span>
                  )}
                </button>
              </React.Fragment>
            );
          })}
          {items.length === 0 && (
            <div className="py-4 text-center text-zinc-500">无匹配操作</div>
          )}
        </div>
      )}
    </div>
  </>,
    document.fullscreenElement ?? document.body
  );
};
