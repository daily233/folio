import React, { useEffect, useState } from "react";
import type { DriveConfig, SyncLogEntry } from "../types/vault";

interface DriveSyncModalProps {
  open: boolean;
  config: DriveConfig;
  logs: SyncLogEntry[];
  vaultRoot: string;
  syncing: boolean;
  onClose: () => void;
  onUpdateConfig: (cfg: DriveConfig) => void;
  onConnectOAuth: (clientId: string, clientSecret: string, rootFolderName: string) => void;
  onSyncNow: () => void;
}

export const DriveSyncModal: React.FC<DriveSyncModalProps> = ({
  open,
  config,
  logs,
  vaultRoot,
  syncing,
  onClose,
  onUpdateConfig,
  onConnectOAuth,
  onSyncNow,
}) => {
  const [clientId, setClientId] = useState(config.clientId);
  const [clientSecret, setClientSecret] = useState(config.clientSecret);
  const [rootFolderName, setRootFolderName] = useState(config.rootFolderName || "FolioVault");

  useEffect(() => {
    setClientId(config.clientId);
    setClientSecret(config.clientSecret);
    setRootFolderName(config.rootFolderName || "FolioVault");
  }, [config]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/60 backdrop-blur-xs flex items-center justify-center p-4"
      onMouseDown={onClose}
    >
      <div
        onMouseDown={(e) => e.stopPropagation()}
        className="w-full max-w-md rounded-2xl bg-[#202026] border border-white/12 p-4 space-y-4 shadow-2xl text-xs"
      >
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <span
              className={`w-2 h-2 rounded-full ${
                syncing ? "bg-sky-400 animate-pulse" : config.enabled ? "bg-emerald-400" : "bg-zinc-500"
              }`}
            />
            <span className="text-sm font-semibold text-zinc-100">Google Drive 实时同步</span>
          </div>
          <button type="button" onClick={onClose} className="text-zinc-500 hover:text-zinc-200">
            ×
          </button>
        </div>

        {/* Mirror Mapping */}
        <div className="p-2.5 rounded-xl bg-[#16161a] border border-white/8 font-mono text-[11px] space-y-1 text-zinc-400">
          <div className="flex justify-between gap-2">
            <span className="text-zinc-500">本地目录</span>
            <span className="truncate text-zinc-200">{vaultRoot}</span>
          </div>
          <div className="flex justify-between gap-2">
            <span className="text-zinc-500">云端目录</span>
            <span className="truncate text-zinc-200">Drive:/{rootFolderName}</span>
          </div>
          {config.accountEmail && (
            <div className="flex justify-between gap-2">
              <span className="text-zinc-500">已连接账号</span>
              <span className="truncate text-emerald-400">{config.accountEmail}</span>
            </div>
          )}
        </div>

        {/* Real-time Sync & Deletion Options */}
        <div className="space-y-2.5">
          <label className="flex items-center justify-between cursor-pointer">
            <span className="text-zinc-200">启用实时文件与目录同步</span>
            <input
              type="checkbox"
              checked={config.enabled}
              onChange={(e) => onUpdateConfig({ ...config, enabled: e.target.checked })}
              className="accent-sky-400 w-3.5 h-3.5"
            />
          </label>
          <label className="flex items-center justify-between cursor-pointer">
            <span className="text-zinc-200">删除操作实时同步至 Google Drive</span>
            <input
              type="checkbox"
              checked={config.syncDeletions}
              onChange={(e) => onUpdateConfig({ ...config, syncDeletions: e.target.checked })}
              className="accent-sky-400 w-3.5 h-3.5"
            />
          </label>
          <div className="flex items-center justify-between gap-2">
            <span className="text-zinc-400">云端删除策略</span>
            <select
              value={config.deleteMode}
              onChange={(e) => onUpdateConfig({ ...config, deleteMode: e.target.value })}
              className="h-7 px-2 rounded-md bg-[#16161a] border border-white/10 text-xs text-zinc-200"
            >
              <option value="trash">移至 Google Drive 回收站</option>
              <option value="permanent">彻底删除</option>
            </select>
          </div>
        </div>

        {/* Google OAuth Credentials */}
        <div className="pt-3 border-t border-white/8 space-y-2">
          <div className="text-zinc-400 font-medium">Google OAuth Desktop 凭据</div>
          <input
            type="text"
            value={rootFolderName}
            onChange={(e) => setRootFolderName(e.target.value)}
            placeholder="云端根目录名（默认 FolioVault）"
            className="w-full h-8 px-2.5 rounded-lg bg-[#16161a] border border-white/10 text-zinc-200 focus:outline-none focus:border-sky-500"
          />
          <input
            type="text"
            value={clientId}
            onChange={(e) => setClientId(e.target.value)}
            placeholder="Google OAuth Client ID"
            className="w-full h-8 px-2.5 rounded-lg bg-[#16161a] border border-white/10 text-zinc-200 focus:outline-none focus:border-sky-500"
          />
          <input
            type="password"
            value={clientSecret}
            onChange={(e) => setClientSecret(e.target.value)}
            placeholder="Google OAuth Client Secret"
            className="w-full h-8 px-2.5 rounded-lg bg-[#16161a] border border-white/10 text-zinc-200 focus:outline-none focus:border-sky-500"
          />
          <div className="flex items-center gap-2 pt-1">
            <button
              type="button"
              onClick={() => onConnectOAuth(clientId, clientSecret, rootFolderName)}
              className="flex-1 py-1.5 rounded-lg bg-sky-500 hover:bg-sky-400 text-zinc-950 font-medium"
            >
              {config.accountEmail ? "重新授权 Google Drive" : "授权并连接 Google Drive"}
            </button>
            <button
              type="button"
              disabled={!config.enabled || syncing}
              onClick={onSyncNow}
              className="px-3 py-1.5 rounded-lg bg-white/8 hover:bg-white/14 disabled:opacity-40 text-zinc-100"
            >
              {syncing ? "同步中…" : "立即同步"}
            </button>
          </div>
        </div>

        {/* Recent Sync Logs */}
        <div className="pt-2.5 border-t border-white/8 space-y-1.5">
          <div className="text-zinc-500">同步动态</div>
          <div className="max-h-28 overflow-y-auto space-y-1 font-mono text-[11px]">
            {logs.length === 0 ? (
              <div className="text-zinc-500">暂无记录</div>
            ) : (
              logs.map((l) => (
                <div key={l.id} className="flex items-start justify-between gap-2 text-zinc-400">
                  <span className={l.status === "error" ? "text-rose-400 truncate" : "truncate"}>
                    {l.detail}
                  </span>
                  <span className="text-zinc-600 shrink-0">{l.timestamp}</span>
                </div>
              ))
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
