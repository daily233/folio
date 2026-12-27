import React from "react";
import { formatBytes } from "../lib/fileTypes";
import type { UpdateCheckResult, UpdateProgress } from "../types/vault";

interface UpdateModalProps {
  open: boolean;
  currentVersion: string;
  checking: boolean;
  downloading: boolean;
  error: string | null;
  result: UpdateCheckResult | null;
  progress: UpdateProgress | null;
  onClose: () => void;
  onCheckAgain: () => void;
  onInstallUpdate: () => void;
  onOpenReleasePage: (url: string) => void;
}

export const UpdateModal: React.FC<UpdateModalProps> = ({
  open,
  currentVersion,
  checking,
  downloading,
  error,
  result,
  progress,
  onClose,
  onCheckAgain,
  onInstallUpdate,
  onOpenReleasePage,
}) => {
  if (!open) return null;

  const hasUpdate = Boolean(result?.hasUpdate);
  const installing = progress?.stage === "installing";

  return (
    <div
      className="fixed inset-0 z-50 bg-black/60 backdrop-blur-xs flex items-center justify-center p-4"
      onMouseDown={() => {
        if (!downloading) onClose();
      }}
    >
      <div
        onMouseDown={(e) => e.stopPropagation()}
        className="w-full max-w-md rounded-2xl bg-[#202026] border border-white/12 p-4 space-y-4 shadow-2xl text-xs"
      >
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2">
            <span
              className={`w-2 h-2 rounded-full ${
                checking || downloading
                  ? "bg-sky-400 animate-pulse"
                  : hasUpdate
                    ? "bg-amber-400"
                    : "bg-emerald-400"
              }`}
            />
            <span className="text-sm font-semibold text-zinc-100">检查更新</span>
          </div>
          {!downloading && (
            <button type="button" onClick={onClose} className="text-zinc-500 hover:text-zinc-200">
              ×
            </button>
          )}
        </div>

        {/* Version Header */}
        <div className="p-3 rounded-xl bg-[#16161a] border border-white/8 flex items-center justify-between">
          <div className="space-y-0.5">
            <div className="text-zinc-400">当前版本</div>
            <div className="font-mono text-sm font-semibold text-zinc-100">v{currentVersion}</div>
          </div>
          {result && (
            <div className="text-right space-y-0.5">
              <div className="text-zinc-400">最新版本</div>
              <div
                className={`font-mono text-sm font-semibold ${
                  hasUpdate ? "text-sky-400" : "text-emerald-400"
                }`}
              >
                v{result.latestVersion}
              </div>
            </div>
          )}
        </div>

        {/* Status Body */}
        {checking && (
          <div className="py-4 text-center text-zinc-400">正在检查 GitHub Releases 最新版本…</div>
        )}

        {!checking && error && (
          <div className="p-3 rounded-xl bg-rose-500/10 border border-rose-500/30 text-rose-300">
            {error}
          </div>
        )}

        {!checking && !error && result && !hasUpdate && (
          <div className="py-3 text-center space-y-1">
            <div className="text-zinc-200 font-medium">当前已是最新版本</div>
            <div className="text-zinc-500">Folio v{result.currentVersion}</div>
          </div>
        )}

        {!checking && !error && result && hasUpdate && (
          <div className="space-y-3">
            <div className="space-y-1.5">
              <div className="flex items-center justify-between text-zinc-400">
                <span>更新内容</span>
                {result.assetSize && (
                  <span className="font-mono text-zinc-500">{formatBytes(result.assetSize)}</span>
                )}
              </div>
              <div className="max-h-36 overflow-y-auto p-2.5 rounded-lg bg-[#16161a] border border-white/8 text-zinc-300 whitespace-pre-wrap leading-relaxed">
                {result.releaseNotes.trim() || `发现新版本 v${result.latestVersion}`}
              </div>
            </div>

            {downloading && (
              <div className="space-y-1.5">
                <div className="flex items-center justify-between font-mono text-[11px] text-zinc-400">
                  <span>{installing ? progress.message ?? "正在安装更新，完成后将自动重启 Folio…" : "正在下载更新…"}</span>
                  <span>
                    {installing ? `${progress.percent}%` : progress
                      ? `${progress.percent}% · ${formatBytes(progress.downloaded)}${
                          progress.total ? ` / ${formatBytes(progress.total)}` : ""
                        }`
                      : "准备中…"}
                  </span>
                </div>
                <div className="h-1.5 rounded-full bg-white/10 overflow-hidden">
                  <div
                    className="h-full bg-sky-400 transition-all duration-150"
                    style={{ width: `${progress?.percent ?? 0}%` }}
                  />
                </div>
              </div>
            )}
          </div>
        )}

        {/* Footer Actions */}
        <div className="flex items-center justify-between gap-2 pt-2 border-t border-white/8">
          <button
            type="button"
            disabled={downloading}
            onClick={() =>
              onOpenReleasePage(result?.releaseUrl ?? "https://github.com/daily233/folio/releases")
            }
            className="text-zinc-400 hover:text-zinc-200 hover:underline"
          >
            查看发行说明
          </button>

          <div className="flex items-center gap-2">
            {!downloading && (
              <button
                type="button"
                disabled={checking}
                onClick={onCheckAgain}
                className="px-3 py-1.5 rounded-lg bg-white/6 hover:bg-white/12 disabled:opacity-40 text-zinc-200"
              >
                重新检查
              </button>
            )}

            {hasUpdate && result?.downloadUrl && (
              <button
                type="button"
                disabled={checking || downloading}
                onClick={onInstallUpdate}
                className="px-3.5 py-1.5 rounded-lg bg-sky-500 hover:bg-sky-400 disabled:opacity-50 text-zinc-950 font-medium"
              >
                {downloading ? (installing ? "安装中…" : "下载中…") : "立即升级"}
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
