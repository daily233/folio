import React, { useState } from "react";
import { FILE_TYPES } from "../lib/fileTypes";
import { collectSubtreeIds, flattenFolders } from "../lib/folderTree";
import type { Asset, FolderNode } from "../types/vault";
import { OutlineIcon } from "./Icons";

interface SidebarProps {
  boards: React.ReactNode;
  folders: FolderNode[];
  assets: Asset[];
  activeNav: string;
  draggingAssetIds: string[];
  hoverDropFolderId: string | null;
  onSelectNav: (nav: string) => void;
  onOpenNewFolder: (parentId: string | null) => void;
  onDropOnFolder: (folderId: string, assetIds: string[]) => void;
  onHoverDropFolder: (folderId: string | null) => void;
  onFolderMenu: (event: React.MouseEvent, node?: FolderNode) => void;
}

export const Sidebar: React.FC<SidebarProps> = ({
  boards,
  folders,
  assets,
  activeNav,
  draggingAssetIds,
  hoverDropFolderId,
  onSelectNav,
  onOpenNewFolder,
  onDropOnFolder,
  onHoverDropFolder,
  onFolderMenu,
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
        <div key={node.id} onContextMenu={e => onFolderMenu(e, node)}>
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
      <div className="space-y-3 flex flex-col flex-1">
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
          <button
            type="button"
            data-drop-folder-id=""
            onMouseEnter={() => draggingAssetIds.length && onHoverDropFolder("")}
            onMouseLeave={() => hoverDropFolderId === "" && onHoverDropFolder(null)}
            onMouseUp={() => {
              if (draggingAssetIds.length) onDropOnFolder("", draggingAssetIds);
              onHoverDropFolder(null);
            }}
            onClick={() => onSelectNav("uncategorized")}
            className={`w-full flex items-center justify-between px-2 py-1.5 rounded-lg transition-colors ${
              hoverDropFolderId === "" ? "ring-1 ring-sky-400 bg-sky-400/15 text-sky-200" :
              activeNav === "uncategorized"
                ? "bg-white/10 text-white font-medium"
                : "text-zinc-300 hover:bg-white/5"
            }`}
          >
            <span className="flex items-center gap-2">
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#a1a1aa" strokeWidth="1.65" strokeLinejoin="round">
                <path d="M3 13l4-9h10l4 9v7H3zM3 13h5l2 3h4l2-3h5" />
              </svg>
              <span>未分类</span>
            </span>
            <span className="font-mono text-zinc-500">{assets.filter(a => !a.folderId).length}</span>
          </button>
          <button className="w-full flex items-center gap-2 px-2 h-7 rounded-md text-zinc-200 hover:bg-white/10 aria-pressed:bg-sky-400/15" aria-pressed={activeNav==="discover"} onClick={()=>onSelectNav("discover")}><svg width="16" height="16" viewBox="0 0 24 24" stroke="#7dd3fc" fill="none" strokeWidth="1.65"><circle cx="12" cy="12" r="9"/><path d="m16 8-2.5 5.5L8 16l2.5-5.5Z"/></svg>CG 探索</button>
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

        {boards}
        {/* Nested Folder Tree */}
        <div onContextMenu={e => onFolderMenu(e)} className="flex-1 space-y-0.5 pt-2 border-t border-white/8">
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

    </aside>
  );
};
