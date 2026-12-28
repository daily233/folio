import type { ReactNode } from "react";

const tabs = { network: "网络采集与剪藏", drive: "Google Drive", storage: "本地存储", updates: "软件更新" };
export type SettingsTab = keyof typeof tabs;

interface Props {
  tab: SettingsTab;
  locked: boolean;
  hasUpdate: boolean;
  onTab: (tab: SettingsTab) => void;
  onClose: () => void;
  children: ReactNode;
}

export function SettingsModal({ tab, locked, hasUpdate, onTab, onClose, children }: Props) {
  return (
    <div className="fixed inset-0 z-50 bg-black/60 backdrop-blur-xs grid place-items-center p-4"
      onMouseDown={e => { if (!locked && e.target === e.currentTarget) onClose(); }}>
      <section role="dialog" aria-modal="true" aria-label="设置"
        className="w-full max-w-lg max-h-[90vh] flex flex-col rounded-2xl bg-[#202026] border border-white/12 text-xs text-zinc-200 shadow-2xl">
        <div className="flex items-center justify-between p-4">
          <div className="inline-flex p-0.5 rounded-md bg-[#16161a] border border-white/10">
            {(Object.keys(tabs) as SettingsTab[]).map(id => (
              <button key={id} disabled={locked} aria-pressed={tab === id} onClick={() => onTab(id)}
                className="relative px-3 h-6 rounded text-zinc-400 hover:text-white aria-pressed:bg-white/12 aria-pressed:text-white">
                {tabs[id]}
                {id === "updates" && hasUpdate && <span className="absolute right-1 top-1 size-1.5 rounded-full bg-sky-400" />}
              </button>
            ))}
          </div>
          <button autoFocus disabled={locked} aria-label="关闭设置" onClick={onClose}
            className="size-7 rounded-md text-base hover:bg-white/10 disabled:opacity-40">×</button>
        </div>
        <div key={tab} className="overflow-auto px-4 pb-4">{children}</div>
      </section>
    </div>
  );
}
