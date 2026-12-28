import { useEffect, useState } from "react";
import { formatBytes } from "../lib/fileTypes";
import { vaultApi, isTauriEnv, type CacheStats } from "../lib/tauri";

type Props = {
  root: string;
  onClose: () => void;
  onSwitch: (path: string, migrate: boolean) => Promise<void>;
};

export function VaultSettingsModal({ root, onClose, onSwitch }: Props) {
  const [settings, setSettings] = useState<Awaited<ReturnType<typeof vaultApi.getStorageSettings>>>();
  const [cache, setCache] = useState<CacheStats>();
  const [target, setTarget] = useState("");
  const [migrate, setMigrate] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (isTauriEnv()) vaultApi.getThumbnailCache().then(setCache).catch(e => setError(String(e)));
    vaultApi.getStorageSettings().then(setSettings).catch(e => setError(String(e)));
  }, []);

  async function change(path: string, copy = false) {
    setBusy(true);
    setError("");
    try {
      await onSwitch(path, copy);
      onClose();
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  }

  async function manageCache(action: "change" | "open" | "clear" | "toggle") {
    if (!cache) return;
    setBusy(true);
    setError("");
    try {
      if (action === "open") return await vaultApi.openInDefaultApp(cache.thumbnailCacheDir);
      if (action === "clear") return setCache(await vaultApi.clearThumbnailCache());
      const path = action === "change" ? await vaultApi.pickCacheDirectory() : cache.thumbnailCacheDir;
      if (path) {
        setCache(await vaultApi.changeThumbnailCache(path, action === "toggle" ? !cache.enabled : cache.enabled));
        window.dispatchEvent(new Event("folio:cache-changed"));
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  }

  const recent = settings?.recentVaults.filter(p => p !== root).slice(0, 8) ?? [];
  return (
      <fieldset disabled={busy} className="min-w-0 space-y-4">
        <div className="bg-[#16161a] p-3 rounded-xl space-y-2">
          <div className="flex justify-between text-zinc-400">当前本地目录
            <button className="text-sky-400" onClick={() => isTauriEnv()
              ? vaultApi.openInDefaultApp(root).catch(e => setError(String(e)))
              : setError("请在桌面端打开目录")}>在资源管理器打开</button>
          </div>
          <div className="break-all">{root}</div>
        </div>
        {settings && ([
          ["importMode", "文件导入方式", "同盘瞬移零拷贝，跨盘自动复制后移除源文件", [["copy", "复制入库"], ["move", "同盘移动入库"]]],
          ["localDeleteMode", "本地删除方式", "回收站可撤回，物理删除不可恢复", [["trash", "移至回收站"], ["permanent", "直接物理删除"]]],
        ] as const).map(([key, label, hint, options]) => (
          <div key={key} className="space-y-1">
            <div className="flex items-center justify-between">
              {label}
              <div className="inline-flex p-0.5 rounded-md bg-[#16161a] border border-white/10">
                {options.map(([value, text]) => (
                  <button key={value} aria-pressed={settings[key] === value}
                    className="px-3 h-6 rounded text-zinc-400 hover:text-white aria-pressed:bg-white/12 aria-pressed:text-white"
                    onClick={async () => {
                      const next = { ...settings, [key]: value };
                      setBusy(true);
                      setError("");
                      try { await vaultApi.setStorageModes(next); setSettings(next); }
                      catch (e) { setError(String(e)); }
                      finally { setBusy(false); }
                    }}>{text}</button>
                ))}
              </div>
            </div>
            <p className="text-zinc-500 text-[11px]">{hint}</p>
          </div>
        ))}
        <div className="flex gap-2">
          <input className="min-w-0 flex-1 h-8 px-2 rounded-lg bg-[#16161a] border border-white/10"
            placeholder="输入或粘贴完整路径" value={target} onChange={e => setTarget(e.target.value)} />
          <button className="rounded-lg bg-white/8 hover:bg-white/12 px-3"
            onClick={() => vaultApi.pickVaultDirectory().then(p => p && setTarget(p)).catch(e => setError(String(e)))}>
            浏览文件夹
          </button>
        </div>
        <div className="space-y-2">
          {[false, true].map(copy => (
            <label key={String(copy)} className="flex gap-2 items-center cursor-pointer">
              <input type="radio" name="mode" checked={copy === migrate} onChange={() => setMigrate(copy)} />
              {copy ? "迁移当前库到新目录" : "仅切换目录"}
              <span className="text-zinc-500">{copy ? "复制素材与索引到空目录" : "打开或新建资产库"}</span>
            </label>
          ))}
        </div>
        <div className="border-t border-white/8 pt-3 space-y-2">
          <div className="flex justify-between text-zinc-400">最近使用过的路径
            <button disabled={!settings || settings.defaultVaultRoot === root} className="text-sky-400 disabled:opacity-40"
              title={settings?.defaultVaultRoot} onClick={() => settings && change(settings.defaultVaultRoot)}>恢复默认路径</button>
          </div>
          <div className="max-h-32 overflow-auto">
            {recent.length === 0 && <span className="text-zinc-500">暂无其他目录</span>}
            {recent.map(p => <button key={p} title={p} onClick={() => change(p)}
              className="block w-full truncate text-left py-1 hover:text-sky-400">{p}</button>)}
          </div>
        </div>
        {cache && (
          <section className="rounded-xl bg-[#16161a] p-3 space-y-2">
            <div className="flex justify-between gap-3">
              <label className="flex items-center gap-2">
                <input type="checkbox" checked={cache.enabled} onChange={() => manageCache("toggle")} />
                缩略图缓存
              </label>
              <span className="text-zinc-400">{cache.count} 张 · {formatBytes(cache.sizeBytes)}</span>
            </div>
            <p className="break-all text-zinc-300">{cache.thumbnailCacheDir}</p>
            <div className="flex items-center gap-3 text-sky-400">
              <button onClick={() => manageCache("change")}>更改</button>
              <button onClick={() => manageCache("open")}>打开</button>
              <button className="ml-auto text-zinc-400 hover:text-rose-400"
                onClick={() => manageCache("clear")}>清空缓存</button>
            </div>
          </section>
        )}
        {error && <div className="text-rose-400 break-all">{error}</div>}
        <button disabled={!target.trim() || target.trim() === root}
          className="w-full rounded-lg py-2 font-medium text-zinc-950 bg-sky-400 disabled:opacity-40"
          onClick={() => change(target.trim(), migrate)}>
          {busy ? "处理中…" : migrate ? "复制并切换" : "切换目录"}
        </button>
      </fieldset>
  );
}
