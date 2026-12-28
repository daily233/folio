import React, { useEffect, useState } from "react";
import { FORMAT_ACCENT, formatBytes, formatDuration } from "../lib/fileTypes";
import { flattenFolders, getFolderPathParts } from "../lib/folderTree";
import type { Asset, DocumentSummary, DriveConfig, FolderNode } from "../types/vault";
import { AssetThumbnail } from "./AssetCard";

interface InspectorDrawerProps {
  boardMode?: boolean;
  selectedAssets: Asset[];
  summary?: DocumentSummary;
  folders: FolderNode[];
  driveConfig: DriveConfig;
  vaultRoot: string;
  renameTrigger: number;
  onExpandAsset: (asset: Asset) => void;
  onUpdateMeta: (payload: {
    assetId: string;
    name?: string;
    tags?: string[];
    note?: string;
    rating?: number;
    pinned?: boolean;
  }) => void;
  onMoveAssets: (assetIds: string[], targetFolderId: string) => void;
  onTagSearch: (tag: string) => void;
  onDeleteAssets: (assetIds: string[]) => void;
}

export const InspectorDrawer: React.FC<InspectorDrawerProps> = ({
  selectedAssets, summary, boardMode,
  folders,
  driveConfig,
  vaultRoot,
  renameTrigger,
  onExpandAsset,
  onUpdateMeta,
  onMoveAssets,
  onTagSearch,
  onDeleteAssets,
}) => {
  const [inspectedId, inspect] = useState<string>();
  const single = boardMode
    ? selectedAssets.find(a => a.id === inspectedId) ?? selectedAssets[0]
    : selectedAssets.length === 1 ? selectedAssets[0] : null;
  const [nameDraft, setNameDraft] = useState("");
  const [noteDraft, setNoteDraft] = useState("");
  const [tagDraft, setTagDraft] = useState("");
  const nameInputRef = React.useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (single) {
      setNameDraft(single.name);
      setNoteDraft(single.note);
      setTagDraft("");
    }
  }, [single?.id, single?.name, single?.note]);

  useEffect(() => {
    if (renameTrigger > 0 && nameInputRef.current) {
      nameInputRef.current.focus();
      nameInputRef.current.select();
    }
  }, [renameTrigger]);

  const flatFolders = flattenFolders(folders);

  if (selectedAssets.length === 0) {
    return (
      <aside className="w-[268px] shrink-0 bg-[#1d1d22] border-l border-white/8 p-3 flex items-center justify-center text-xs text-zinc-500">
        未选择素材
      </aside>
    );
  }

  if (!single) {
    const ids = selectedAssets.map((a) => a.id);
    return (
      <aside className="w-[268px] shrink-0 bg-[#1d1d22] border-l border-white/8 p-3.5 space-y-4 overflow-y-auto text-xs">
        <div className="p-4 rounded-xl bg-white/4 border border-white/8 text-center space-y-1">
          <div className="text-sm font-semibold text-zinc-100">已选 {selectedAssets.length} 项</div>
          <div className="text-zinc-500">直接拖动选中项即可批量归类或拖出</div>
        </div>
        <div className="space-y-1.5">
          <div className="text-zinc-400">批量移动目录</div>
          <select
            defaultValue=""
            onChange={(e) => {
              if (e.target.value !== "__none__") {
                onMoveAssets(ids, e.target.value);
              }
            }}
            className="w-full h-8 px-2 rounded-lg bg-[#25252b] border border-white/10 text-xs text-zinc-200"
          >
            <option value="__none__" disabled>
              选择目标文件夹…
            </option>
            <option value="">根目录（未分类）</option>
            {flatFolders.map((f) => (
              <option key={f.id} value={f.id}>
                {"　".repeat(f.depth)}
                {f.name}
              </option>
            ))}
          </select>
        </div>
        <button
          type="button"
          onClick={() => onDeleteAssets(ids)}
          className="w-full py-1.5 rounded-lg border border-white/10 bg-white/4 hover:border-rose-500/60 hover:text-rose-400 text-zinc-400 transition-colors"
        >
          删除所选 {selectedAssets.length} 项
        </button>
      </aside>
    );
  }

  const accent = FORMAT_ACCENT[single.format] ?? "#94a3b8";
  const pathParts = getFolderPathParts(single.folderId, folders);
  const driveRel =
    pathParts.length > 0
      ? `${driveConfig.rootFolderName}/${pathParts.join("/")}/${single.name}`
      : `${driveConfig.rootFolderName}/${single.name}`;
  const dimText = [
    single.width && single.height ? `${single.width} × ${single.height}` : null,
    single.durationSec ? formatDuration(single.durationSec) : null,
    single.fps,
  ].filter(Boolean).join(" · ") || single.format;

  return (
    <aside className="w-[268px] shrink-0 bg-[#1d1d22] border-l border-white/8 p-3 flex flex-col justify-between gap-3 overflow-y-auto text-xs">
      <div className="space-y-3.5">
        {boardMode && selectedAssets.length > 1 && (
          <select aria-label="查看所选画布素材" value={single.id} onChange={e => inspect(e.target.value)}
            className="w-full h-8 px-2 rounded-md bg-[#25252b] border border-white/10">
            {selectedAssets.map((a,i) => <option key={a.id} value={a.id}>{i+1}/{selectedAssets.length} · {a.name}</option>)}
          </select>
        )}
        {/* Preview + Color Spectrum Bar */}
        <div className="space-y-2">
          <div
            onClick={() => onExpandAsset(single)}
            title="在中间画布展开"
            className="aspect-video rounded-lg overflow-hidden border border-white/10 cursor-pointer"
          >
            <AssetThumbnail asset={single} compact />
          </div>
          {single.palette.length > 0 && (
            <div className="h-2.5 rounded-md overflow-hidden flex border border-white/10">
              {single.palette.map((hex, i) => (
                <span key={i} className="flex-1 h-full" style={{ background: hex }} title={hex} />
              ))}
            </div>
          )}
        </div>

        {/* Editable Name */}
        <input
          ref={nameInputRef}
          type="text"
          value={nameDraft}
          onChange={(e) => setNameDraft(e.target.value)}
          onBlur={() => {
            const trimmed = nameDraft.trim();
            if (trimmed && trimmed !== single.name) {
              onUpdateMeta({ assetId: single.id, name: trimmed });
            } else {
              setNameDraft(single.name);
            }
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter") (e.target as HTMLInputElement).blur();
          }}
          className="w-full px-2 py-1 rounded-md bg-transparent hover:bg-white/5 focus:bg-white/8 border border-transparent focus:border-sky-500/70 font-semibold text-xs text-zinc-100 focus:outline-none"
        />

        {/* Folder Selector */}
        <div className="flex items-center justify-between gap-2">
          <span className="text-zinc-500 shrink-0">文件夹</span>
          <select
            value={single.folderId}
            onChange={(e) => onMoveAssets([single.id], e.target.value)}
            className="flex-1 h-7 px-2 rounded-md bg-[#25252b] border border-white/10 text-xs text-zinc-200 focus:outline-none"
          >
            <option value="">根目录（未分类）</option>
            {flatFolders.map((f) => (
              <option key={f.id} value={f.id}>
                {"　".repeat(f.depth)}
                {f.name}
              </option>
            ))}
          </select>
        </div>

        {/* Tags */}
        <div className="space-y-1.5">
          <div className="text-zinc-500">标签</div>
          <div className="flex flex-wrap gap-1">
            {single.tags.map((t) => (
              <span
                key={t}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded-md bg-white/6 border border-white/10 text-zinc-200"
              >
                <button type="button" onClick={() => onTagSearch(t)} className="hover:underline">{t}</button>
                <button
                  type="button"
                  onClick={() =>
                    onUpdateMeta({
                      assetId: single.id,
                      tags: single.tags.filter((x) => x !== t),
                    })
                  }
                  className="text-zinc-500 hover:text-zinc-100"
                >
                  ×
                </button>
              </span>
            ))}
            <input
              type="text"
              value={tagDraft}
              onChange={(e) => setTagDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && tagDraft.trim()) {
                  const next = tagDraft.trim();
                  if (!single.tags.includes(next)) {
                    onUpdateMeta({ assetId: single.id, tags: [...single.tags, next] });
                  }
                  setTagDraft("");
                }
              }}
              placeholder="+ 标签"
              className="w-20 px-2 py-0.5 rounded-md bg-white/5 border border-white/10 text-zinc-200 placeholder:text-zinc-500 focus:outline-none focus:border-sky-500/70"
            />
          </div>
        </div>

        {/* Notes (备注) */}
        <div className="space-y-1.5">
          <div className="text-zinc-500">备注</div>
          <textarea
            rows={3}
            value={noteDraft}
            onChange={(e) => setNoteDraft(e.target.value)}
            onBlur={() => {
              if (noteDraft !== single.note) {
                onUpdateMeta({ assetId: single.id, note: noteDraft });
              }
            }}
            placeholder="添加备注…"
            className="w-full p-2 rounded-lg bg-[#25252b] border border-white/10 text-xs text-zinc-200 placeholder:text-zinc-500 resize-none focus:outline-none focus:border-sky-500/70"
          />
        </div>

        {/* File Info */}
        <div className="pt-3 border-t border-white/8 space-y-2">
          <div className="flex items-center justify-between">
            <span className="text-zinc-500">评分</span>
            <div className="flex items-center gap-0.5">
              {[1, 2, 3, 4, 5].map((n) => (
                <button
                  key={n}
                  type="button"
                  onClick={() =>
                    onUpdateMeta({
                      assetId: single.id,
                      rating: single.rating === n ? 0 : n,
                    })
                  }
                  className={`text-sm leading-none ${
                    n <= single.rating ? "text-amber-400" : "text-zinc-600 hover:text-zinc-400"
                  }`}
                >
                  ★
                </button>
              ))}
            </div>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-zinc-500">类型</span>
            <span className="inline-flex items-center gap-1.5 font-mono text-zinc-200">
              <span className="w-1.5 h-1.5 rounded-full" style={{ background: accent }} />
              {single.format}
            </span>
          </div>
          {summary?.path === single.absPath && (
            <div className="space-y-1">
              {summary.title && <div className="truncate" title={summary.title}>{summary.title}</div>}
              {summary.author && <div className="truncate text-zinc-400">作者 · {summary.author}</div>}
              <div className="text-zinc-300">{summary.stats}</div>
            </div>
          )}
          {single.codec && (
            <div className="flex items-center justify-between gap-2">
              <span className="text-zinc-500">编码</span>
              <span className="font-mono text-zinc-300">{single.codec}</span>
            </div>
          )}
          <div className="flex items-center justify-between">
            <span className="text-zinc-500">规格</span>
            <span className="font-mono text-zinc-200 text-right">{dimText}</span>
          </div>
          <div className="flex items-center justify-between">
            <span className="text-zinc-500">大小</span>
            <span className="font-mono text-zinc-200">{formatBytes(single.sizeBytes)}</span>
          </div>
          {single.createdAt && (
            <div className="flex items-center justify-between gap-2">
              <span className="text-zinc-500">创建时间</span>
              <span className="font-mono text-zinc-300">{single.createdAt}</span>
            </div>
          )}
          <div className="flex items-center justify-between">
            <span className="text-zinc-500">修改时间</span>
            <span className="font-mono text-zinc-300">{single.modifiedAt.slice(0, 16)}</span>
          </div>
        </div>

        {/* Local ↔ Google Drive Mirrored Path */}
        <div className="p-2.5 rounded-lg bg-white/4 border border-white/8 space-y-1.5 font-mono text-[11px]">
          <div className="flex items-center justify-between">
            <span className="text-zinc-400 font-sans text-xs">镜像路径</span>
            <span
              className={`inline-flex items-center gap-1 font-sans text-xs ${
                driveConfig.enabled ? "text-emerald-400" : "text-zinc-500"
              }`}
            >
              <span
                className={`w-1.5 h-1.5 rounded-full ${
                  driveConfig.enabled ? "bg-emerald-400" : "bg-zinc-600"
                }`}
              />
              {driveConfig.enabled
                ? single.syncStatus === "synced"
                  ? "已同步"
                  : "待同步"
                : "仅本地"}
            </span>
          </div>
          <div className="text-zinc-400 break-all" title={single.absPath}>
            {single.absPath || `${vaultRoot}\\${single.relativePath}`}
          </div>
          <div className="text-zinc-500 break-all">Drive:/{driveRel}</div>
        </div>
      </div>

      {/* Delete (Syncs Deletion to Google Drive) */}
      <button
        type="button"
        onClick={() => onDeleteAssets([single.id])}
        className="w-full py-1.5 rounded-lg border border-white/10 bg-white/4 hover:border-rose-500/60 hover:text-rose-400 text-zinc-400 transition-colors shrink-0"
      >
        删除文件
      </button>
    </aside>
  );
};
