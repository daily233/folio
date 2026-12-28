import { useState, useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { FolderNode } from "../types/vault";
import { flattenFolders } from "../lib/folderTree";

type Toast = (s: string) => void;
type Site = { name: string; url: string; searchUrlTemplate: string | null };
type Settings = {
  cloud: boolean;
  port: number | null;
  token: string;
  sites: [string, Site[]][];
};
type Item = {
  imageUrl: string;
  preview: string;
  pageUrl: string;
  sourceSite: string;
  title: string;
  author: string;
  prompt: string;
  negativePrompt: string;
  seed: string;
  sampler: string;
  model: string;
  width: number;
  height: number;
  tags: string[];
  saved: boolean;
};
type Results = {
  translatedQuery: string | null;
  items: Item[];
  status: [string, string][];
};
const prefs = (cloud?: boolean) =>
  invoke<Settings>("network_settings", { cloud: cloud ?? null });
const control =
  "rounded-md bg-[#29292f] hover:bg-[#363640] text-zinc-200 px-2 h-7 shrink-0 disabled:opacity-50";
const all = ["polyhaven", "ambientcg", "sketchfab", "civitai", "lexica"];
const presets: [string, string, string[]][] = [
  ["全部精选", "", all],
  ["UE5 写实", "environment", ["polyhaven", "sketchfab"]],
  ["PBR & HDRI", "PBR HDRI", all.slice(0, 2)],
  ["风格化 3D", "stylized", ["sketchfab", "lexica"]],
  ["MJ & Prompt", "fantasy", all.slice(3)],
  ["概念原画", "concept art", all.slice(3)],
];
export function NetworkSettings({ toast }: { toast: Toast }) {
  const [s, set] = useState<Settings>();
  const [msg, say] = useState("");
  useEffect(() => {
    prefs()
      .then(set)
      .catch((e) => say(String(e)));
  }, []);
  if (!s) return <p>{msg || "连接中…"}</p>;
  return (
    <div className="space-y-4 py-2">
      <label className="flex gap-2 items-center">
        <input
          type="checkbox"
          checked={s.cloud}
          onChange={(e) =>
            void prefs(e.target.checked)
              .then(set)
              .catch((e) => say(String(e)))
          }
        />
        网络收录优先直传云盘（防公司电脑落盘加密）
      </label>
      <div className="flex justify-between items-center">
        <span className={s.port ? "text-emerald-300" : "text-red-300"}>
          {s.port ? "● 运行中 · 127.0.0.1:" + s.port : "● 服务未启动"}
        </span>
        <button
          className={control}
          onClick={() =>
            navigator.clipboard
              .writeText(s.token)
              .then(() => say("已复制 Token"))
              .catch((e) => toast(String(e)))
          }
        >
          复制 Token
        </button>
      </div>
      <p className="text-zinc-400 leading-6">
        Chrome / Edge 扩展管理 → 开发者模式 → 加载已解压的扩展
        <br />
        选择 extensions/folio-clipper，在弹窗中填入端口和 Token。
      </p>
      {msg}
    </div>
  );
}
export function DiscoverView({
  folders,
  settingsOpen,
  toast,
}: {
  folders: FolderNode[];
  settingsOpen: boolean;
  toast: Toast;
}) {
  const [s, set] = useState<Settings>();
  const [query, type] = useState("");
  const [online, setOnline] = useState(
    () => localStorage.getItem("folio.discover.online") !== "off",
  );
  const [translation, setTranslation] = useState<{
    input: string;
    online: boolean;
    terms: string | null;
  }>();
  const translatedQuery =
    translation?.input === query.trim() && translation.online === online
      ? translation.terms
      : null;
  const searchTerms = translatedQuery || query.trim();

  const [index, choose] = useState(0);
  const [sources, filter] = useState(all);
  const [min, limit] = useState(1280);
  const [folderId, target] = useState("");
  const [rows, update] = useState<Item[]>([]);
  const [status, report] = useState("");
  const [url, select] = useState("");
  const [busy, saving] = useState("");
  const seq = useRef(0);
  const current = rows.find((r) => r.imageUrl === url);
  function mark(imageUrl: string) {
    update((items) =>
      items.map((i) => (i.imageUrl === imageUrl ? { ...i, saved: true } : i)),
    );
  }
  useEffect(() => {
    if (!settingsOpen)
      prefs()
        .then(set)
        .catch((e) => toast(String(e)));
  }, [settingsOpen, toast]);
  useEffect(() => {
    const off = listen<{ imageUrl: string }>("folio://clipped", (e) =>
      mark(e.payload.imageUrl),
    );
    return () => {
      void off.then((f) => f());
    };
  }, []);
  async function run(q = query, src = sources, m = min) {
    const id = ++seq.current;
    report("搜索中…");
    select("");
    update([]);
    // Publish each source independently so a timeout cannot hide successful results.
    const failures: string[] = [];
    let count = 0;
    await Promise.all(
      src.map(async (source) => {
        try {
          const result = await invoke<Results>("discover", {
            query: q,
            online,
            sources: [source],
            minDimension: m,
          });
          if (seq.current !== id) return;
          setTranslation({
            input: q.trim(),
            online,
            terms: result.translatedQuery,
          });
          for (const [site, err] of result.status)
            if (err) failures.push(site + " " + err);
          if (result.items.length) {
            count += result.items.length;
            update((items) => items.concat(result.items));
            report("");
          }
        } catch (e) {
          failures.push(source + " " + String(e));
        }
      }),
    );
    if (seq.current === id)
      report(
        [count ? "" : "未找到匹配素材", ...failures]
          .filter(Boolean)
          .join(" · "),
      );
  }
  useEffect(() => {
    const t = setTimeout(() => {
      if (!seq.current) void run();
    }, 100);
    return () => clearTimeout(t);
  }, []);
  function visit(link: string) {
    if (/^https:\/\//i.test(link))
      void openUrl(link).catch((e) => toast(String(e)));
  }
  async function visitSite(site: Site) {
    if (!searchTerms || !site.searchUrlTemplate) return visit(site.url);
    try {
      visit(
        await invoke<string>("site_search_url", {
          name: site.name,
          query: searchTerms,
          online: online && !translatedQuery,
        }),
      );
    } catch (e) {
      toast(String(e));
    }
  }
  async function save(item: Item) {
    saving(item.imageUrl);
    try {
      const r = await invoke<{ duplicate: boolean }>("ingest", {
        clip: { ...item, folderId },
      });
      mark(item.imageUrl);
      if (r.duplicate) toast("✓ 已入库");
    } catch (e) {
      toast(String(e));
    } finally {
      saving("");
    }
  }
  function action(i: Item) {
    return (
      <button
        disabled={!!busy || i.saved || !s}
        className="rounded-md bg-sky-300 px-3 py-1.5 text-zinc-950 font-medium disabled:bg-zinc-300"
        onClick={(e) => {
          e.stopPropagation();
          void save(i);
        }}
      >
        {i.saved
          ? "✓ 已入库"
          : busy === i.imageUrl
            ? "收录中…"
            : s?.cloud
              ? "云盘优先入库"
              : "一键入库"}
      </button>
    );
  }
  return (
    <div className="flex flex-col min-w-0 w-full text-xs text-zinc-200 px-4 pt-2 gap-2">
      <form
        className="flex gap-1 items-center overflow-x-auto shrink-0 pb-1"
        onSubmit={(e) => {
          e.preventDefault();
          void run();
        }}
      >
        <input
          id="cg-search"
          className={control + " w-36 grow"}
          value={query}
          placeholder="中文 / English ↵"
          onChange={(e) => type(e.target.value)}
        />
        <button className={control}>搜索</button>
        {presets.map(([label, q, src], n) => (
          <button
            type="button"
            key={label}
            aria-pressed={index === n}
            className={
              control + " aria-pressed:text-sky-200 aria-pressed:bg-sky-400/20"
            }
            onClick={() => {
              choose(n);
              type(q);
              filter(src);
              void run(q, src);
            }}
          >
            {label}
          </button>
        ))}
        <select
          aria-label="最长边"
          className={control}
          value={min}
          onChange={(e) => {
            limit(+e.target.value);
            void run(query, sources, +e.target.value);
          }}
        >
          {[1280, 1920, 0].map((m) => (
            <option key={m} value={m}>
              {m ? "≥ " + m + "px" : "不限"}
            </option>
          ))}
        </select>
        <select
          aria-label="目标文件夹"
          className={control + " max-w-36"}
          value={folderId}
          onChange={(e) => target(e.target.value)}
        >
          <option value="">未分类</option>
          {flattenFolders(folders).map((f) => (
            <option key={f.id} value={f.id}>
              {f.relativePath}
            </option>
          ))}
        </select>
        <select
          className={control}
          aria-label="来源"
          value={
            sources.length === 1
              ? sources[0]
              : sources.length === all.length
                ? ""
                : "preset"
          }
          onChange={(e) => {
            const src = e.target.value ? [e.target.value] : all;
            filter(src);
            choose(-1);
            void run(query, src);
          }}
        >
          <option value="">全部来源</option>
          {sources.length > 1 && sources.length < all.length && (
            <option disabled value="preset">
              {sources.length} 个来源
            </option>
          )}
          {all.map((a) => (
            <option key={a}>{a}</option>
          ))}
        </select>
      </form>
      <div className="flex gap-3 items-start text-zinc-400">
        <details className="flex-1 min-w-0">
          <summary className="cursor-pointer text-zinc-400 hover:text-white">
            精选外站直达
          </summary>
          <div className="max-h-44 overflow-auto">
            {s?.sites.map(([group, sites]) => (
              <div
                key={group}
                className="flex items-center flex-wrap gap-1 mt-2"
              >
                <span className="text-zinc-400">{group}</span>
                {sites.map((site) => (
                  <button
                    key={site.name}
                    className={control}
                    title={
                      searchTerms && site.searchUrlTemplate
                        ? "按关键词搜该站 · " + searchTerms
                        : "打开精选首页"
                    }
                    onClick={() => void visitSite(site)}
                  >
                    {site.name} ↗
                  </button>
                ))}
              </div>
            ))}
          </div>
        </details>
        {translatedQuery && (
          <button
            type="button"
            title={"填入搜索框 · " + translatedQuery}
            className="max-w-[45%] truncate hover:text-sky-200"
            onClick={() => {
              type(translatedQuery);
              document.getElementById("cg-search")?.focus();
            }}
          >
            英文检索词：{translatedQuery}
          </button>
        )}
        <label
          className="flex gap-1 items-center hover:text-white"
          title="仅将未识别的中文片段发送至 MyMemory"
        >
          <input
            type="checkbox"
            checked={online}
            onChange={(e) => {
              setOnline(e.target.checked);
              localStorage.setItem(
                "folio.discover.online",
                e.target.checked ? "on" : "off",
              );
            }}
          />
          在线补译
        </label>
      </div>
      {status && (
        <div className="text-zinc-400 truncate" title={status}>
          {status}
        </div>
      )}
      <div className="flex min-h-0 flex-1 gap-3">
        <div className="flex-1 overflow-auto">
          <div style={{ columns: "230px", columnGap: 12 }}>
            {rows.map((i) => (
              <article
                key={i.imageUrl}
                className="group relative rounded-lg overflow-hidden break-inside-avoid mb-3 bg-zinc-800 cursor-pointer"
                onClick={() => select(i.imageUrl)}
              >
                <img
                  loading="lazy"
                  referrerPolicy="no-referrer"
                  src={i.preview}
                  className="w-full min-h-28 object-cover"
                  alt={i.title}
                />
                <div className="p-2">
                  <div className="flex justify-between text-zinc-400">
                    <span>
                      {i.sourceSite === "polyhaven"
                        ? "Powered by Poly Haven"
                        : i.sourceSite}
                      {i.tags.includes("PBR ZIP")
                        ? " · ZIP"
                        : i.tags.includes("预览") || i.tags.includes("渲染预览")
                          ? " · 预览"
                          : ""}
                    </span>
                    {i.width > 0 && (
                      <span>
                        {i.sourceSite === "polyhaven" ? "最高 " : ""}
                        {i.width} × {i.height}
                      </span>
                    )}
                  </div>
                  <p className="line-clamp-2 mt-1">{i.prompt || i.title}</p>
                </div>
                <div
                  className={
                    "absolute bottom-2 right-2 " +
                    (i.saved
                      ? ""
                      : "opacity-0 group-hover:opacity-100 focus-within:opacity-100")
                  }
                >
                  {action(i)}
                </div>
              </article>
            ))}
          </div>
        </div>
        {current && (
          <aside className="w-72 overflow-auto border-l border-white/10 pl-3 space-y-3 break-words">
            <button className="float-right text-lg" onClick={() => select("")}>
              ×
            </button>
            <p>{current.title || current.sourceSite}</p>
            <img
              src={current.preview}
              className="w-full rounded-lg"
              referrerPolicy="no-referrer"
            />
            <div>
              {current.author} · {current.width} × {current.height}
            </div>
            <div className="flex gap-2">
              {action(current)}
              <button
                className={control}
                onClick={() => visit(current.pageUrl)}
              >
                来源 ↗
              </button>
            </div>
            <p className="text-sky-300">{current.tags.join(" · ")}</p>
            {current.prompt && (
              <button
                className={control}
                onClick={() =>
                  navigator.clipboard
                    .writeText(current.prompt)
                    .then(() => toast("已复制 Prompt"))
                    .catch((e) => toast(String(e)))
                }
              >
                复制 Prompt
              </button>
            )}
            <p className="whitespace-pre-wrap leading-5">{current.prompt}</p>
            {current.negativePrompt && (
              <p>Negative Prompt · {current.negativePrompt}</p>
            )}
            <p>
              {[current.model, current.sampler, current.seed]
                .filter(Boolean)
                .join(" · ")}
            </p>
          </aside>
        )}
      </div>
    </div>
  );
}
