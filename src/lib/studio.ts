export const clamp = (n: number, min: number, max: number) =>
  Math.max(min, Math.min(max, n));
export function seekQueue(
  v: Pick<
    HTMLVideoElement,
    "currentTime" | "seeking" | "addEventListener" | "removeEventListener"
  > & { fastSeek?: (t: number) => void },
) {
  let pending: number | undefined;
  function pump() {
    if (pending === undefined || v.seeking) return;
    const t = pending;
    pending = undefined;
    if (typeof v.fastSeek === "function" && Math.abs(t - v.currentTime) > 1) {
      try {
        v.fastSeek(t);
        return;
      } catch {
        /* WebView may expose a stub */
      }
    }
    v.currentTime = t;
  }
  v.addEventListener("seeked", pump);
  function dispose() {
    pending = undefined;
    v.removeEventListener("seeked", pump);
  }
  return {
    move(t: number) {
      pending = t;
      pump();
    },
    finish(t: number) {
      dispose();
      v.currentTime = t;
    },
    dispose,
  };
}
export type View = { x: number; y: number; k: number };
export function zoomAt(v: View, x: number, y: number, k: number) {
  k = clamp(k, 0.05, 8);
  return { x: x - ((x - v.x) * k) / v.k, y: y - ((y - v.y) * k) / v.k, k };
}
export type Box = { x: number; y: number; width: number; height: number };
export function pack<T extends Box>(items: T[], x: number, y: number) {
  const limit =
    Math.sqrt(items.reduce((s, b) => s + b.width * b.height, 0)) * 1.35;
  let left = x,
    top = y,
    h = 0;
  return items
    .slice()
    .sort((a, b) => b.height - a.height)
    .map((b) => {
      if (left > x && left + b.width > x + limit) {
        top += h + 8;
        left = x;
        h = 0;
      }
      const next = { ...b, x: left, y: top };
      left += b.width + 8;
      h = Math.max(h, b.height);
      return next;
    });
}
