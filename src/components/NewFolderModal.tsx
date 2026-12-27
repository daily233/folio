import React, { useEffect, useState } from "react";
import { findFolderNode, getFolderPathParts } from "../lib/folderTree";
import type { FolderNode } from "../types/vault";
import { FOLDER_COLORS, FOLDER_ICON_KEYS, OutlineIcon } from "./Icons";

interface NewFolderModalProps {
  open: boolean;
  parentId: string | null;
  folders: FolderNode[];
  vaultRoot: string;
  driveRootName: string;
  onClose: () => void;
  onConfirm: (parentId: string | null, name: string, icon: string, color: string) => void;
}

export const NewFolderModal: React.FC<NewFolderModalProps> = ({
  open,
  parentId,
  folders,
  vaultRoot,
  driveRootName,
  onClose,
  onConfirm,
}) => {
  const parentNode = parentId ? findFolderNode(parentId, folders)?.node : null;
  const [name, setName] = useState("");
  const [icon, setIcon] = useState("folder");
  const [color, setColor] = useState("#60a5fa");

  useEffect(() => {
    if (open) {
      setName("");
      setIcon(parentNode?.icon ?? "folder");
      setColor(parentNode?.color ?? "#60a5fa");
    }
  }, [open, parentNode?.icon, parentNode?.color]);

  if (!open) return null;

  const baseParts = parentId ? getFolderPathParts(parentId, folders) : [];
  const fullParts = [...baseParts, name.trim() || "新分类"];

  const submit = () => {
    if (!name.trim()) return;
    onConfirm(parentId, name.trim(), icon, color);
    onClose();
  };

  return (
    <div
      className="fixed inset-0 z-50 bg-black/60 backdrop-blur-xs flex items-center justify-center p-4"
      onMouseDown={onClose}
    >
      <div
        onMouseDown={(e) => e.stopPropagation()}
        className="w-full max-w-sm rounded-2xl bg-[#202026] border border-white/12 p-4 space-y-3.5 shadow-2xl text-xs"
      >
        <div className="flex items-center justify-between">
          <span className="text-sm font-semibold text-zinc-100">
            {parentNode ? `在「${parentNode.name}」下新建子文件夹` : "新建分类文件夹"}
          </span>
          <button type="button" onClick={onClose} className="text-zinc-500 hover:text-zinc-200">
            ×
          </button>
        </div>

        <div className="space-y-2">
          <input
            autoFocus
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submit();
              if (e.key === "Escape") onClose();
            }}
            placeholder="文件夹名称…"
            className="w-full h-8 px-2.5 rounded-lg bg-[#16161a] border border-white/12 text-zinc-100 focus:outline-none focus:border-sky-500"
          />
          <div className="p-2 rounded-lg bg-white/4 border border-white/8 font-mono text-[11px] text-zinc-400 space-y-0.5 break-all">
            <div>
              本地：{vaultRoot}\{fullParts.join("\\")}
            </div>
            <div>
              云端：Drive:/{driveRootName}/{fullParts.join("/")}
            </div>
          </div>
        </div>

        <div className="space-y-1.5">
          <div className="text-zinc-500">图标</div>
          <div className="grid grid-cols-7 gap-1.5">
            {FOLDER_ICON_KEYS.map((ic) => (
              <button
                key={ic}
                type="button"
                onClick={() => setIcon(ic)}
                className={`h-8 rounded-lg border flex items-center justify-center transition-colors ${
                  icon === ic
                    ? "border-sky-500 bg-sky-500/15"
                    : "border-white/10 bg-white/4 hover:bg-white/8"
                }`}
              >
                <OutlineIcon name={ic} color={color} />
              </button>
            ))}
          </div>
        </div>

        <div className="space-y-1.5">
          <div className="text-zinc-500">颜色</div>
          <div className="flex items-center gap-2">
            {FOLDER_COLORS.map((c) => (
              <button
                key={c}
                type="button"
                onClick={() => setColor(c)}
                className={`w-5 h-5 rounded-full transition-transform ${
                  color === c ? "ring-2 ring-offset-2 ring-offset-[#202026] ring-sky-400 scale-110" : ""
                }`}
                style={{ background: c }}
              />
            ))}
          </div>
        </div>

        <div className="flex items-center justify-end gap-2 pt-1">
          <button
            type="button"
            onClick={onClose}
            className="px-3 py-1.5 rounded-lg bg-white/6 hover:bg-white/10 text-zinc-300"
          >
            取消
          </button>
          <button
            type="button"
            onClick={submit}
            className="px-3.5 py-1.5 rounded-lg bg-sky-500 hover:bg-sky-400 text-zinc-950 font-medium"
          >
            创建并同步
          </button>
        </div>
      </div>
    </div>
  );
};
