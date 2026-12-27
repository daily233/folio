import { useEffect, useRef, useState, type PointerEvent } from "react";
import { clamp, seekQueue } from "./studio";
export function clock(t: number) {
  const n = Math.round(t * 10);
  return (
    String(Math.floor(n / 600)).padStart(2, "0") +
    ":" +
    ((n % 600) / 10).toFixed(1).padStart(4, "0")
  );
}
export function useVideoScrub(
  players: () => HTMLVideoElement[],
  toggle: () => void,
) {
  const drag = useRef<{
    x: number;
    y: number;
    start: number;
    duration: number;
    target?: number;
    queues: ReturnType<typeof seekQueue>[];
    id: number;
  } | null>(null);
  const [hud, set] = useState<number>();
  useEffect(() => () => drag.current?.queues.forEach((q) => q.dispose()), []);
  function move(e: PointerEvent) {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    const dx = e.clientX - d.x;
    if (d.target === undefined) {
      if (Math.hypot(dx, e.clientY - d.y) <= 4) return;
      d.queues = players().map((v) => {
        v.pause();
        return seekQueue(v);
      });
    }
    d.target = clamp(
      d.start + (dx / e.currentTarget.clientWidth) * d.duration,
      0,
      d.duration,
    );
    set(d.target);
    d.queues.forEach((q) => q.move(d.target!));
  }
  function end(e: PointerEvent) {
    const d = drag.current;
    if (!d || d.id !== e.pointerId) return;
    if (e.type === "pointerup" && d.target === undefined) move(e);
    drag.current = null;
    set(undefined);
    if (d.target !== undefined) {
      const t =
        e.type === "pointerup"
          ? clamp(
              d.start +
                ((e.clientX - d.x) / e.currentTarget.clientWidth) * d.duration,
              0,
              d.duration,
            )
          : d.target;
      players().forEach((v) => v.pause());
      d.queues.forEach((q) => q.finish(t));
    } else if (e.type === "pointerup") toggle();
  }
  const duration = drag.current?.duration ?? 0;
  return {
    handlers: {
      onPointerDown(e: PointerEvent) {
        const vs = players(),
          duration = Math.min(...vs.map((v) => v.duration));
        if (
          e.button ||
          drag.current ||
          !Number.isFinite(duration) ||
          duration <= 0
        )
          return;
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = {
          id: e.pointerId,
          x: e.clientX,
          y: e.clientY,
          start: vs[0].currentTime,
          duration,
          queues: [],
        };
      },
      onPointerMove: move,
      onPointerUp: end,
      onLostPointerCapture: end,
      onPointerCancel: end,
    },
    hud: hud !== undefined && (
      <div className="absolute bottom-3 left-1/2 -translate-x-1/2 bg-black/80 rounded px-4 py-2 text-xs font-mono pointer-events-none">
        {clock(hud)} / {clock(duration)}
        <div className="mt-1 h-0.5 bg-white/20">
          <div
            className="h-full bg-blue-400"
            style={{ width: (hud / duration) * 100 + "%" }}
          />
        </div>
      </div>
    ),
  };
}
