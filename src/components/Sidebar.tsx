import React, { useState } from "react";
import { FILE_TYPES } from "../lib/fileTypes";
import { collectSubtreeIds, flattenFolders } from "../lib/folderTree";
import type { Asset, FolderNode } from "../types/vault";
import { OutlineIcon } from "./Icons";

interface SidebarProps {
  folders: FolderNode[];
  assets: Asset[];
  activeNav: string;
  draggingAssetIds: string[];
  hoverDropFolderId: string | null;
  onSelectNav: (nav: string) => void;
  onOpenNewFolder: (parentId: string | null) => void;
  onDropOnFolder: (folderId: string, assetIds: string[]) => void;
  onHoverDropFolder: (folderId: string | null) => void;
  onImportClick: () => void;
  onSwitchVault: () => void;
  vaultRoot: string;
}

export const Sidebar: React.FC<SidebarProps> = ({
  folders,
  assets,
  activeNav,
  draggingAssetIds,
  hoverDropFolderId,
  onSelectNav,
  onOpenNewFolder,
  onDropOnFolder,
  onHoverDropFolder,
  onImportClick,
  onSwitchVault,
  vaultRoot,
}) => {
  const [expanded, setExpanded] = useState<Record<string, boolean>>({});
  const totalFolders = flattenFolders(folders).length;

  const isExpanded = (id: string) => expanded[id] ?? true;
  const toggleExpand = (id: string) =>
    setExpanded((prev) => ({ ...prev, [id]: !(prev[id] ?? true) }));

  const renderNodes = (nodes: FolderNode[], depth = 0) =>
    nodes.map((node) => {
      const navKey = `folder:${node.id}`;
      const isActive = activeNav === navKey;
      const hasKids = node.children.length > 0;
      const open = isExpanded(node.id);
      const subtreeIds = collectSubtreeIds(node);
      const count = assets.filter((a) => subtreeIds.includes(a.folderId)).length;
      const isDropOver = hoverDropFolderId === node.id;

      return (
        <div key={node.id}>
          <div
            data-drop-folder-id={node.id}
            style={{ paddingLeft: `${6 + depth * 14}px` }}
            onMouseEnter={() => {
              if (draggingAssetIds.length > 0) onHoverDropFolder(node.id);
            }}
            onMouseLeave={() => {
              if (hoverDropFolderId === node.id) onHoverDropFolder(null);
            }}
            onMouseUp={() => {
              if (draggingAssetIds.length > 0) {
                onDropOnFolder(node.id, draggingAssetIds);
                onHoverDropFolder(null);
              }
            }}
            className={`group flex items-center justify-between pr-1.5 py-1 rounded-lg transition-colors cursor-pointer ${
              isDropOver
                ? "bg-sky-500/20 ring-1 ring-sky-400 text-white"
                : isActive
                  ? "bg-white/10 text-white font-medium"
                  : "text-zinc-300 hover:bg-white/5"
            }`}
          >
            <div
              className="flex items-center gap-1.5 min-w-0 flex-1"
              onClick={() => onSelectNav(navKey)}
            >
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  toggleExpand(node.id);
                }}
                className={`w-3.5 h-3.5 flex items-center justify-center text-zinc-500 shrink-0 ${
                  hasKids ? "" : "opacity-0 pointer-events-none"
                }`}
              >
                <svg
                  className={`w-2.5 h-2.5 transition-transform ${open ? "rotate-90" : ""}`}
                  viewBox="0 0 12 12"
                  fill="currentColor"
                >
                  <polygon points="3,2 9,6 3,10" />
                </svg>
              </button>
              <OutlineIcon name={node.icon} color={node.color} className="w-4 h-4" />
              <span className="truncate">{node.name}</span>
            </div>

            <div className="flex items-center gap-1 shrink-0">
              <button
                type="button"
                title="新建子文件夹（同步到本地与 Drive）"
                onClick={(e) => {
                  e.stopPropagation();
                  onOpenNewFolder(node.id);
                }}
                className="opacity-0 group-hover:opacity-100 w-4 h-4 rounded hover:bg-white/10 flex items-center justify-center text-zinc-400 hover:text-white"
              >
                +
              </button>
              <span className="font-mono tabular-nums text-zinc-500">{count}</span>
            </div>
          </div>
          {hasKids && open && renderNodes(node.children, depth + 1)}
        </div>
      );
    });

  return (
    <aside className="w-[228px] shrink-0 bg-[#1d1d22] border-r border-white/8 p-2.5 flex flex-col justify-between gap-3 overflow-y-auto text-xs select-none">
      <div className="space-y-3">
        {/* All */}
        <div className="space-y-0.5">
          <button
            type="button"
            onClick={() => onSelectNav("all")}
            className={`w-full flex items-center justify-between px-2 py-1.5 rounded-lg transition-colors ${
              activeNav === "all"
                ? "bg-white/10 text-white font-medium"
                : "text-zinc-300 hover:bg-white/5"
            }`}
          >
            <span className="flex items-center gap-2">
              <OutlineIcon name="gridAll" color="#a1a1aa" />
              <span>全部</span>
            </span>
            <span className="font-mono text-zinc-500">{assets.length}</span>
          </button>
        </div>

        {/* File Type Classification */}
        <div className="space-y-0.5 pt-2 border-t border-white/8">
          <div className="px-2 pb-1 text-zinc-500 font-medium">文件类型</div>
          {FILE_TYPES.map((ft) => {
            const key = `type:${ft.id}`;
            const count = assets.filter((a) => a.fileType === ft.id).length;
            return (
              <button
                key={ft.id}
                type="button"
                onClick={() => onSelectNav(key)}
                className={`w-full flex items-center justify-between px-2 py-1.5 rounded-lg transition-colors ${
                  activeNav === key
                    ? "bg-white/10 text-white font-medium"
                    : "text-zinc-300 hover:bg-white/5"
                }`}
              >
                <span className="flex items-center gap-2">
                  <OutlineIcon name={ft.icon} color={ft.color} />
                  <span>{ft.label}</span>
                </span>
                <span className="font-mono text-zinc-500">{count}</span>
              </button>
            );
          })}
        </div>

        {/* Nested Folder Tree */}
        <div className="space-y-0.5 pt-2 border-t border-white/8">
          <div className="px-2 pb-1 flex items-center justify-between text-zinc-500 font-medium">
            <span>文件夹 ({totalFolders})</span>
            <button
              type="button"
              title="新建文件夹（同步到本地与 Drive）"
              onClick={() => onOpenNewFolder(null)}
              className="w-5 h-5 rounded hover:bg-white/10 flex items-center justify-center text-zinc-300 hover:text-white"
            >
              +
            </button>
          </div>
          {folders.length === 0 ? (
            <div className="px-2 py-2 text-zinc-500">点击右上角 + 新建分类</div>
          ) : (
            renderNodes(folders)
          )}
        </div>
      </div>

      {/* Vault Footer Actions */}
      <div className="pt-2.5 border-t border-white/8 space-y-1.5">
        <button
          type="button"
          onClick={onImportClick}
          className="w-full py-1.5 rounded-lg bg-white/8 hover:bg-white/12 text-zinc-200 font-medium transition-colors"
        >
          + 导入本地文件
        </button>
        <button
          type="button"
          onClick={onSwitchVault}
          title={vaultRoot}
          className="w-full px-2 py-1 rounded-md hover:bg-white/5 flex items-center gap-2 text-zinc-400 hover:text-zinc-200"
        >
          <OutlineIcon name="folder" color="#60a5fa" className="w-4 h-4 shrink-0" />
          <span className="flex-1 truncate text-left" dir="auto">{vaultRoot.split(/[\\/]/).filter(Boolean).pop() || vaultRoot}</span>
          <span className="text-sky-400">更改</span>
        </button>
      </div>
    </aside>
  );
};
