import { useLayoutEffect, useEffect, useRef, useState } from "react";
import type { Asset } from "../types/vault";
import { cachedVideoSource, toAssetUrl, videoSource, vaultApi } from "../lib/tauri";
import { clamp } from "../lib/studio";
import { clock, useVideoScrub } from "../lib/useVideoScrub";
import { matchesPinyinFields } from "../lib/pinyinSearch";
import { AssetThumbnail } from "./AssetCard";

export function Picker({
  anchor,
  assets,
  pick,
  close,
  kind,
}: {
  assets: Asset[];
  pick: (a: Asset) => void;
  close: () => void;
  anchor?: { x: number; y: number };
  kind?: string;
}) {
  const [query, set] = useState(""),
    [type, filter] = useState(kind ?? "");
  const panel = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const node = panel.current;
    if (!node || !anchor) return;
    function place() {
      if (!node || !anchor) return;
      const { width, height } = node.getBoundingClientRect();
      node.style.left =
        Math.max(12, Math.min(anchor.x, innerWidth - width - 12)) + "px";
      node.style.top =
        Math.max(12, Math.min(anchor.y, innerHeight - height - 12)) + "px";
    }
    place();
    const observer = new ResizeObserver(place);
    observer.observe(node);
    window.addEventListener("resize", place);
    return () => {
      observer.disconnect();
      window.removeEventListener("resize", place);
    };
  }, [anchor]);
  const ghost = useRef<HTMLDivElement>(null);
  const origin = useRef<{ x: number; y: number } | undefined>(undefined);
  const [limit, more] = useState(48);
  const list = assets.filter(
    (a) =>
      ["image", "video"].includes(a.fileType) &&
      (!type || a.fileType === type) &&
      query
        .trim()
        .split(/\s+/)
        .every((q) =>
          q.startsWith("#")
            ? matchesPinyinFields(a.tags, q.slice(1))
            : matchesPinyinFields(
                [
                  a.relativePath,
                  a.name,
                  a.fileType === "video" ? "视频" : "图片",
                  a.format,
                  ...a.tags,
                ],
                q,
              ),
        ),
  );
  return (
    <div
      ref={panel}
      className={`studio z-40 w-96 flex flex-col bg-zinc-900 border border-white/15 rounded-lg shadow-xl p-2 ${
        anchor
          ? "fixed max-w-[calc(100vw-24px)] max-h-[min(26rem,calc(100vh-24px))]"
          : "absolute top-12 left-1/2 -translate-x-1/2 max-w-full max-h-[75%]"
      }`}
    >
      <div className="flex gap-1">
        <input
          autoFocus
          className="min-w-0 flex-1 p-2"
          placeholder="名称、文件夹、#标签"
          value={query}
          onChange={(e) => set(e.target.value)}
        />
        {!kind && (
          <select value={type} onChange={(e) => filter(e.target.value)}>
            <option value="">全部</option>
            <option value="image">图片</option>
            <option value="video">视频</option>
          </select>
        )}
        <button onClick={close}>×</button>
      </div>
      <div
        ref={ghost}
        className="fixed hidden pointer-events-none w-14 h-12 rounded overflow-hidden shadow-xl z-50"
      />
      <div className="overflow-auto">
        {list.slice(0, limit).map((a) => (
          <button
            key={a.id}
            className="flex gap-2 items-center text-left w-full"
            onClick={() => pick(a)}
            onPointerDown={(e) => {
              // Native Tauri file drops can consume HTML drag events on Windows.
              if (!kind && !e.button) {
                origin.current = { x: e.clientX, y: e.clientY };
                e.currentTarget.setPointerCapture(e.pointerId);
              }
            }}
            onPointerMove={(e) => {
              const start = origin.current,
                preview = ghost.current;
              if (
                !start ||
                !preview ||
                !e.currentTarget.hasPointerCapture(e.pointerId)
              )
                return;
              if (Math.hypot(e.clientX - start.x, e.clientY - start.y) < 4)
                return;
              if (!preview.firstChild) {
                const image = e.currentTarget.querySelector("img");
                preview.append(
                  image?.cloneNode() ?? document.createTextNode(a.name),
                );
              }
              const parent = anchor
                ? { left: 0, top: 0 }
                : preview.parentElement!.getBoundingClientRect();
              Object.assign(preview.style, {
                display: "block",
                left: e.clientX - parent.left + 10 + "px",
                top: e.clientY - parent.top + 10 + "px",
              });
            }}
            onLostPointerCapture={() => {
              origin.current = undefined;
              if (ghost.current) {
                ghost.current.style.display = "none";
                ghost.current.replaceChildren();
              }
            }}
            onDragStart={(e) => e.preventDefault()}
          >
            <span className="relative block w-12 h-10 shrink-0 overflow-hidden">
              <AssetThumbnail asset={a} mini />
            </span>
            <span className="truncate">
              {a.name}
              <br />
              <small className="text-zinc-400">{a.relativePath}</small>
            </span>
          </button>
        ))}
        {limit < list.length && (
          <button onClick={() => more(limit + 48)}>更多</button>
        )}
        {!list.length && "没有匹配素材"}
      </div>
    </div>
  );
}
export function Loop({ asset }: { asset: Asset }) {
  const [url, set] = useState<string>();
  useEffect(() => {
    void videoSource(asset.id, asset.absPath).then((url) =>
      set(url ?? undefined),
    );
  }, [asset]);
  return (
    <video
      className="absolute inset-0 size-full object-fill"
      src={url}
      autoPlay
      loop
      muted
      playsInline
    />
  );
}
export function CompareViewer({
  pair,
  assets,
  change,
  exit,
}: {
  pair: Asset[];
  assets: Asset[];
  change: (a: Asset[]) => void;
  exit: () => void;
}) {
  const video = pair[0].fileType === "video";
  const [wipe, mode] = useState(false),
    [split, slide] = useState(50),
    [index, replace] = useState<number>();
  const [scale, zoom] = useState(1),
    [pan, set] = useState({ x: 0, y: 0 });
  const [urls, load] = useState<Record<string, string>>({}),
    [mute, sound] = useState([false, true]);
  const [time, tick] = useState(0),
    [duration, length] = useState(0),
    [playing, play] = useState(false);
  const [errors, fail] = useState<number[]>([]);
  const stage = useRef<HTMLDivElement>(null),
    drag = useRef<{ x: number; y: number } | null>(null);
  const players = () =>
    Array.from(stage.current?.querySelectorAll("video") ?? []);
  const sources = JSON.stringify(pair.map((a) => [a.id, a.absPath]).sort());
  useEffect(() => {
    let live = true;
    load({});
    tick(0);
    length(0);
    play(false);
    fail([]);
    if (video && !cachedVideoSource(pair[0].id))
      void Promise.all(pair.map((a) => videoSource(a.id, a.absPath))).then(
        (u) => {
          if (live) {
            load(Object.fromEntries(pair.map((a, i) => [a.id, u[i] ?? ""])));
            fail(u.flatMap((url, i) => (url ? [] : [i])));
          }
        },
      );
    return () => {
      live = false;
    };
  }, [sources, video]);
  function toggle() {
    const vs = players();
    if (!duration) return;
    if (vs.some((v) => !v.paused)) {
      vs.forEach((v) => v.pause());
      return;
    }
    if (vs[0].currentTime >= duration) vs.forEach((v) => (v.currentTime = 0));
    vs.forEach((v) => void v.play().catch(() => vs.forEach((p) => p.pause())));
  }
  const scrub = useVideoScrub(players, toggle);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (e.key === "Escape") index === undefined ? exit() : replace(undefined);
      if (
        e.code === "Space" &&
        video &&
        index === undefined &&
        !(e.target as HTMLElement).closest(
          "input:not([type=range]),textarea,select",
        )
      ) {
        e.preventDefault();
        if (!e.repeat) toggle();
      }
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  function magnify(k: number) {
    zoom(clamp(k, 0.5, 4));
    if (k <= 1) set({ x: 0, y: 0 });
  }
  function original() {
    const media = stage.current?.querySelector<
      HTMLVideoElement | HTMLImageElement
    >("video,img");
    if (!media) return;
    const [w, h] =
      media instanceof HTMLVideoElement
        ? [media.videoWidth, media.videoHeight]
        : [media.naturalWidth, media.naturalHeight];
    magnify(Math.max(w / media.clientWidth, h / media.clientHeight));
  }
  const canScrub = video && scale === 1;
  return (
    <div className="studio relative flex flex-col flex-1 min-w-0">
      <div className="tools">
        <button onClick={exit}>← 返回</button>
        <button aria-pressed={!wipe} onClick={() => mode(false)}>
          左右并排
        </button>
        <button aria-pressed={wipe} onClick={() => mode(true)}>
          卷帘对比
        </button>
        <button
          onClick={() => {
            fail(errors.map((i) => 1 - i));
            change([...pair].reverse());
          }}
        >
          A ⇄ B
        </button>
        <button onClick={() => magnify(1)}>适应</button>
        <button onClick={() => magnify(scale - 0.25)}>−</button>
        {Math.round(scale * 100)}%
        <button onClick={() => magnify(scale + 0.25)}>+</button>
        <button onClick={original}>1:1</button>
      </div>
      <div className="flex">
        {pair.map((a, i) => (
          <button
            className="truncate w-1/2"
            key={i}
            onClick={() => replace(i)}
            title={a.name + " · 替换"}
          >
            {i ? "B" : "A"} ↻ {a.name}{" "}
            {a.width && a.height ? a.width + "×" + a.height : ""}
          </button>
        ))}
      </div>
      <div
        ref={stage}
        className="relative flex flex-1 min-h-0 overflow-hidden touch-none"
        style={{
          cursor: scrub.hud ? "ew-resize" : scale > 1 ? "grab" : "default",
        }}
        onWheel={(e) => magnify(scale * Math.exp(-e.deltaY * 0.001))}
        onDoubleClick={() => magnify(scale === 1 ? 2 : 1)}
        {...(canScrub
          ? scrub.handlers
          : {
              onPointerDown(e: React.PointerEvent) {
                if (scale > 1 && !e.button) {
                  e.currentTarget.setPointerCapture(e.pointerId);
                  drag.current = { x: e.clientX - pan.x, y: e.clientY - pan.y };
                }
              },
              onPointerMove(e: React.PointerEvent) {
                if (drag.current)
                  set({
                    x: e.clientX - drag.current.x,
                    y: e.clientY - drag.current.y,
                  });
              },
              onLostPointerCapture() {
                drag.current = null;
              },
            })}
      >
        {pair.map((a, i) => (
          <div
            key={a.id}
            className={
              wipe
                ? "absolute inset-0 overflow-hidden bg-zinc-950"
                : "relative w-1/2 overflow-hidden bg-zinc-950"
            }
            style={{
              clipPath: wipe && i ? "inset(0 0 0 " + split + "%)" : undefined,
            }}
          >
            <div
              className="size-full pointer-events-none"
              style={{
                transform:
                  "translate(" +
                  pan.x +
                  "px," +
                  pan.y +
                  "px) scale(" +
                  scale +
                  ")",
              }}
            >
              {video ? (
                <video
                  className="size-full object-contain"
                  src={cachedVideoSource(a.id) || urls[a.id] || undefined}
                  muted={mute[i]}
                  playsInline
                  onError={() => fail((old) => [...old, i])}
                  onLoadedMetadata={() => {
                    const d = Math.min(...players().map((v) => v.duration));
                    if (Number.isFinite(d)) length(d);
                  }}
                  onPlay={() => play(true)}
                  onPause={() => play(false)}
                  onEnded={() => players().forEach((v) => v.pause())}
                  onTimeUpdate={(e) => {
                    if (i) return;
                    const [v, b] = players(),
                      t = e.currentTarget.currentTime;
                    tick(t);
                    if (!v.paused && duration && t >= duration)
                      players().forEach((p) => p.pause());
                    else if (
                      !v.paused &&
                      b &&
                      !b.seeking &&
                      Math.abs(t - b.currentTime) > 0.12
                    )
                      b.currentTime = t;
                  }}
                />
              ) : (
                <img
                  className="size-full object-contain"
                  src={toAssetUrl(a.absPath) ?? undefined}
                />
              )}
            </div>
          </div>
        ))}
        {wipe && (
          <div
            className="absolute inset-y-0 w-5 -translate-x-1/2 cursor-ew-resize grid place-items-center"
            style={{
              left: split + "%",
              background:
                "linear-gradient(90deg,transparent 45%,white 45% 55%,transparent 55%)",
            }}
            onDoubleClick={(e) => e.stopPropagation()}
            onPointerDown={(e) => {
              e.stopPropagation();
              e.currentTarget.setPointerCapture(e.pointerId);
            }}
            onPointerMove={(e) => {
              if (e.currentTarget.hasPointerCapture(e.pointerId)) {
                const r = stage.current!.getBoundingClientRect();
                slide(clamp(((e.clientX - r.left) * 100) / r.width, 0, 100));
              }
            }}
          >
            <span className="bg-white text-black rounded-full p-1">↔</span>
          </div>
        )}
        {scrub.hud}
      </div>
      {video && (
        <div className="tools">
          <button onClick={toggle}>{playing ? "暂停" : "播放"}</button>
          <input
            className="flex-1 min-w-12"
            type="range"
            min={0}
            max={duration}
            step="any"
            value={time}
            onChange={(e) =>
              players().forEach((v) => (v.currentTime = +e.target.value))
            }
          />
          {clock(time)} / {clock(duration)}
          {pair.map((a, i) => (
            <button
              key={i}
              onClick={() =>
                errors.includes(i)
                  ? vaultApi.openInDefaultApp(a.absPath)
                  : sound(mute.map((m, j) => (i === j ? !m : m)))
              }
            >
              {i ? "B" : "A"}{" "}
              {errors.includes(i)
                ? "在默认应用打开"
                : mute[i]
                  ? "静音"
                  : "有声"}
            </button>
          ))}
        </div>
      )}
      {index !== undefined && (
        <Picker
          assets={assets.filter((a) => !pair.some((b) => b.id === a.id))}
          kind={pair[0].fileType}
          close={() => replace(undefined)}
          pick={(a) => {
            change(pair.map((b, i) => (i === index ? a : b)));
            replace(undefined);
          }}
        />
      )}
    </div>
  );
}
