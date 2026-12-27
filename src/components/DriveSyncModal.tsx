import React, { useEffect, useState } from "react";
import type { DriveConfig, SyncLogEntry } from "../types/vault";

interface DriveSyncModalProps {
  open: boolean;
  config: DriveConfig;
  logs: SyncLogEntry[];
  vaultRoot: string;
  syncing: boolean;
  onStorage: () => void;
  onDisconnect: () => void;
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
  onClose, onStorage, onDisconnect,
  onUpdateConfig,
  onConnectOAuth,
  onSyncNow,
}) => {
  const [clientId, setClientId] = useState(config.clientId);
  const [clientSecret, setClientSecret] = useState(config.clientSecret);
  const [rootFolderName, setRootFolderName] = useState(config.rootFolderName || "FolioVault");

  const [advanced, setAdvanced] = useState(false);
  const [missing, setMissing] = useState(false);
  const connected = Boolean(config.connected || config.accountEmail);
  const login = () => {
    if (!clientId.trim() && !config.hasBuiltInOAuth) {
      setAdvanced(true);
      setMissing(true);
      return;
    }
    onConnectOAuth(clientId.trim(), clientSecret.trim(), rootFolderName);
  };

  useEffect(() => {
    setAdvanced(false);
    setMissing(false);
    setClientId(config.clientId);
    setClientSecret(config.clientSecret);
    setRootFolderName(config.rootFolderName || "FolioVault");
  }, [open, config.clientId, config.clientSecret, config.rootFolderName]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 bg-black/60 backdrop-blur-xs flex items-center justify-center p-4"
      onMouseDown={onClose}
    >
      <div
        onMouseDown={(e) => e.stopPropagation()}
        className="w-full max-w-md max-h-[90vh] overflow-auto rounded-2xl bg-[#202026] border border-white/12 p-4 space-y-4 shadow-2xl text-xs"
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

        <fieldset disabled={syncing} className="min-w-0 space-y-3">
          <div className="p-3 rounded-xl bg-[#16161a] border border-white/8 space-y-3">
            {connected ? <>
              <div className="flex justify-between gap-2">
                <span className="truncate text-zinc-100">{config.accountEmail || "已连接 Google Drive"}</span>
                <span className="shrink-0 text-zinc-400">{syncing ? "处理中…" : config.enabled ? "同步已开启" : "已暂停"}</span>
              </div>
              <div className="flex gap-4 items-center">
                <button disabled={!config.enabled} onClick={onSyncNow}
                  className="px-3 py-1.5 rounded-lg bg-sky-400 text-zinc-950 disabled:opacity-40">立即同步</button>
                <button onClick={login}>切换账号</button>
                <button className="ml-auto text-zinc-400 hover:text-rose-400" onClick={onDisconnect}>退出登录</button>
              </div>
            </> : <button onClick={login}
              className="w-full flex items-center justify-center gap-2 py-2 bg-zinc-100 hover:bg-white text-zinc-950 rounded-lg font-medium">
              <svg width="16" height="16" viewBox="0 0 24 24" fill="none" strokeWidth="4" aria-hidden="true">
                <path stroke="#ea4335" d="M5 6.5A9 9 0 0 1 18.5 6"/>
                <path stroke="#fbbc05" d="M5 6.5A9 9 0 0 0 5 17.5"/>
                <path stroke="#34a853" d="M5 17.5A9 9 0 0 0 18.5 18"/>
                <path stroke="#4285f4" d="M18 18.6Q21 16 21 12H12"/>
              </svg>
              {syncing ? "等待浏览器授权…" : "使用 Google 账号登录"}
            </button>}
          </div>
          <div className="flex items-center gap-3">
            <span className="text-zinc-400 shrink-0">本地目录</span>
            <span className="truncate flex-1" title={vaultRoot}>{vaultRoot}</span>
            <button onClick={onStorage} className="text-sky-400 shrink-0">更改</button>
          </div>
          <div className="flex items-center gap-3">
            <span className="text-zinc-400 shrink-0">云端目录</span>
            <input value={rootFolderName} onChange={e => setRootFolderName(e.target.value)}
              className="min-w-0 flex-1 h-7 px-2 rounded-md bg-[#16161a] border border-white/10" />
            {rootFolderName !== config.rootFolderName && <button disabled={!rootFolderName.trim()}
              onClick={() => onUpdateConfig({ ...config, rootFolderName: rootFolderName.trim() })}>保存</button>}
          </div>

        {/* Real-time Sync & Deletion Options */}
        <div className="space-y-2.5">
          <label className="flex items-center justify-between cursor-pointer">
            <span className="text-zinc-200">启用实时文件与目录同步</span>
            <input
              type="checkbox"
              disabled={!connected} checked={config.enabled}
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

        <div className="pt-3 border-t border-white/8 space-y-2">
          <button aria-expanded={advanced} className="text-zinc-400 hover:text-zinc-200"
            onClick={() => setAdvanced(!advanced)}>{advanced ? "▾" : "▸"} 高级 OAuth 配置（自定义凭据）</button>
          {advanced && <>
          {missing && !clientId.trim() && <p className="text-amber-300">请填写 Google Desktop Client ID 后登录</p>}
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
          <button className="text-sky-400" onClick={() => {
            if (connected) login();
            else onUpdateConfig({ ...config, clientId: clientId.trim(), clientSecret: clientSecret.trim() });
          }}>{connected ? "重新授权并保存" : "保存凭据"}</button>
          </>}
        </div>
        </fieldset>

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
