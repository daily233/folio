import { useEffect, useRef, useState } from "react";
import { clamp, seekQueue } from "../lib/studio";
import { clock } from "../lib/useVideoScrub";

function time(t: number) {
  return [Math.floor(t / 60), Math.floor(t % 60)]
    .map((n) => String(n).padStart(2, "0"))
    .join(":");
}

export function VideoControls({
  video,
  toggle,
  fullscreen,
  scrubbing,
  full,
}: {
  video: HTMLVideoElement;
  toggle: () => void;
  fullscreen: () => void;
  scrubbing: boolean;
  full: boolean;
}) {
  const [idle, setIdle] = useState(false);
  const [hover, setHover] = useState(false);
  const [preview, show] = useState<number>();
  const [target, seek] = useState<number>();
  const queue = useRef<ReturnType<typeof seekQueue> | null>(null);
  const [, refresh] = useState(0);
  const paused = video.paused;
  useEffect(() => {
    const update = () => refresh((n) => n + 1);
    const events = [
      "play",
      "pause",
      "ended",
      "durationchange",
      "timeupdate",
      "progress",
      "volumechange",
      "ratechange",
      "seeked",
    ];
    events.forEach((name) => video.addEventListener(name, update));
    update();
    return () => {
      events.forEach((name) => video.removeEventListener(name, update));
      queue.current?.dispose();
    };
  }, [video]);
  useEffect(() => {
    const player = video.parentElement!;
    let timer: number;
    function wake() {
      clearTimeout(timer);
      setIdle(false);
      if (!paused && !hover && !scrubbing && target === undefined)
        timer = window.setTimeout(() => setIdle(true), 2000);
    }
    wake();
    player.addEventListener("pointermove", wake);
    return () => {
      clearTimeout(timer);
      player.removeEventListener("pointermove", wake);
    };
  }, [video, paused, hover, scrubbing, target]);

  const duration = Number.isFinite(video.duration) ? video.duration : 0;
  const current = target ?? video.currentTime;
  const percent = (t: number) => clamp(t / (duration || 1), 0, 1) * 100 + "%";
  const muted = video.muted || !video.volume;
  function button(
    label: string,
    path: string,
    run: () => void,
    active?: boolean,
  ) {
    return (
      <button
        title={label}
        aria-label={label}
        aria-pressed={active}
        onClick={run}
        className="grid size-7 shrink-0 place-items-center rounded-md hover:bg-white/10 aria-pressed:text-sky-400"
      >
        <svg
          aria-hidden="true"
          width="16"
          height="16"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.75"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d={path} />
        </svg>
      </button>
    );
  }
  function at(e: React.PointerEvent) {
    const r = e.currentTarget.getBoundingClientRect();
    return clamp((e.clientX - r.left) / r.width, 0, 1) * duration;
  }
  function finish(e: React.PointerEvent) {
    if (!queue.current) return;
    queue.current.finish(e.type === "pointerup" ? at(e) : (target ?? current));
    queue.current = null;
    seek(undefined);
    show(undefined);
  }
  return (
    <div
      onPointerEnter={() => setHover(true)}
      onPointerLeave={() => setHover(false)}
      onPointerDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
      className={`absolute inset-x-2 bottom-2 rounded-lg border border-white/10 bg-[#1b1b20]/95 px-3 pb-1.5 text-xs text-zinc-100 shadow-lg transition-opacity has-[:focus-visible]:opacity-100 has-[:focus-visible]:pointer-events-auto ${idle && !paused && !scrubbing ? "opacity-0 pointer-events-none duration-300" : "opacity-100 duration-75"}`}
    >
      <div
        className="group relative flex h-5 items-center touch-none cursor-pointer"
        role="slider"
        tabIndex={0}
        aria-label="播放进度"
        aria-valuemin={0}
        aria-valuemax={duration}
        aria-valuenow={current}
        onKeyDown={(e) => {
          if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
            e.stopPropagation();
            e.preventDefault();
            video.currentTime = clamp(
              current + (e.key === "ArrowLeft" ? -5 : 5),
              0,
              duration,
            );
          }
        }}
        onPointerDown={(e) => {
          if (e.button || !duration || queue.current) return;
          e.currentTarget.setPointerCapture(e.pointerId);
          queue.current = seekQueue(video);
          const t = at(e);
          show(t);
          seek(t);
          queue.current.move(t);
        }}
        onPointerMove={(e) => {
          const t = at(e);
          show(t);
          if (queue.current && e.currentTarget.hasPointerCapture(e.pointerId)) {
            seek(t);
            queue.current.move(t);
          }
        }}
        onPointerLeave={() => show(undefined)}
        onPointerUp={finish}
        onPointerCancel={finish}
        onLostPointerCapture={finish}
      >
        <div className="relative w-full h-1 group-hover:h-1.5 transition-all rounded-full bg-white/10">
          {Array.from({ length: video.buffered.length }, (_, i) => {
            const start = video.buffered.start(i);
            return (
              <span
                key={i}
                className="absolute h-full bg-white/25 rounded-full"
                style={{
                  left: percent(start),
                  width: percent(video.buffered.end(i) - start),
                }}
              />
            );
          })}
          <div
            className="absolute h-full bg-sky-400 rounded-full"
            style={{ width: percent(current) }}
          />
          <span
            className="absolute top-1/2 -translate-x-1/2 -translate-y-1/2 size-2.5 rounded-full bg-sky-400"
            style={{ left: percent(current) }}
          />
        </div>
        {preview !== undefined && (
          <span
            className="absolute bottom-full -translate-x-1/2 bg-black/90 rounded px-2 py-1 font-mono pointer-events-none"
            style={{ left: `clamp(36px,${percent(preview)},100% - 36px)` }}
          >
            {clock(preview)}
          </span>
        )}
      </div>
      <div className="flex items-center flex-wrap gap-1">
        {button(
          paused ? "播放 (Space)" : "暂停 (Space)",
          paused ? "M6 4v16l14-8z" : "M8 5v14M16 5v14",
          toggle,
        )}
        <span className="font-mono mr-auto">
          {time(current)} / {time(duration)}
        </span>
        {button(
          muted ? "取消静音" : "静音",
          "M3 9h4l5-5v16l-5-5H3z " +
            (muted ? "M16 10l5 5m0-5-5 5" : "M16 8q4 4 0 8M19 5q6 7 0 14"),
          () => {
            if (!video.volume) video.volume = 0.5;
            video.muted = !muted;
          },
        )}
        <input
          aria-label="音量"
          type="range"
          min="0"
          max="1"
          step="0.01"
          value={muted ? 0 : video.volume}
          onChange={(e) => {
            video.volume = e.target.valueAsNumber;
            video.muted = false;
          }}
          className="w-14 h-1 accent-sky-400"
        />
        <button
          className="w-10 font-mono hover:text-sky-400"
          title="播放倍速"
          aria-label="播放倍速"
          onClick={() => {
            video.playbackRate =
              video.playbackRate >= 2 ? 0.5 : video.playbackRate + 0.5;
          }}
        >
          {video.playbackRate}×
        </button>
        {button(
          "循环播放",
          "M3 11V9q0-3 3-3h14l-3-3m3 3-3 3M21 13v2q0 3-3 3H4l3 3m-3-3 3-3",
          () => {
            video.loop = !video.loop;
            refresh((n) => n + 1);
          },
          video.loop,
        )}
        {button(
          full ? "退出全屏 (F)" : "全屏 (F)",
          full
            ? "M9 3v6H3m12-6v6h6M9 21v-6H3m12 6v-6h6"
            : "M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6",
          fullscreen,
        )}
      </div>
    </div>
  );
}
