import {
  memo,
  useEffect,
  useMemo,
  useRef,
  useState,
  type PointerEvent,
} from "react";
import { detail, item, save, type Board, type Item } from "../lib/boards";
import { clamp, pack, zoomAt, type View, type Box } from "../lib/studio";
import { toAssetUrl } from "../lib/tauri";
import type { Asset } from "../types/vault";
import { AssetThumbnail } from "./AssetCard";
import { Loop, Picker } from "./CompareViewer";
import { matchesPinyinText } from "../lib/pinyinSearch";

type Crop = { x: number; y: number; w: number; h: number };
const full = { x: 0, y: 0, w: 1, h: 1 };
const corners = ["nw", "ne", "sw", "se"];
const edges = [...corners, "n", "s", "e", "w"];
const align = [
  "左对齐",
  "水平居中",
  "右对齐",
  "顶对齐",
  "垂直居中",
  "底对齐",
  "等宽",
  "等高",
];
const tools = ["置顶", "置底", "翻转", "去色", "裁切", "重置裁切", "移除"];
const Media = memo(function Media({
  a,
  large,
  playing,
}: {
  a: Asset;
  large: boolean;
  playing: boolean;
}) {
  return (
    <>
      <AssetThumbnail asset={a} mini />
      {large && a.fileType === "image" && (
        <img
          className="absolute inset-0 size-full"
          src={toAssetUrl(a.absPath) ?? undefined}
          draggable={false}
        />
      )}
      {playing && <Loop asset={a} />}
    </>
  );
});
function bounds(items: Item[]) {
  const x = Math.min(...items.map((b) => b.x)),
    y = Math.min(...items.map((b) => b.y));
  return {
    x,
    y,
    width: Math.max(...items.map((b) => b.x + b.width)) - x,
    height: Math.max(...items.map((b) => b.y + b.height)) - y,
  };
}
function Tool({
  label,
  path,
  run,
  active,
}: {
  label: string;
  path: string;
  run: React.MouseEventHandler<HTMLButtonElement>;
  active?: boolean;
}) {
  return (
    <button
      title={label}
      aria-label={label}
      aria-pressed={active}
      onClick={run}
      data-board-tool
      className={`cursor-pointer w-7 h-7 shrink-0 rounded-md border grid place-items-center transition-colors ${
        active
          ? "bg-sky-500/15 border-sky-500/60 text-sky-300"
          : "bg-[#16161a] border-white/10 text-zinc-400 hover:text-zinc-100 hover:bg-white/8"
      }`}
    >
      <svg
        width="16"
        height="16"
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.75"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        <path d={path} />
      </svg>
    </button>
  );
}
type Props = {
  onSelection: (ids: string[]) => void;
  id: string;
  assets: Asset[];
  exit: () => void;
  error: (s: string) => void;
  pin: boolean;
  togglePin: () => void;
  blocked: boolean;
  fitOnOpen: boolean;
};
export function InfiniteBoard({
  id,
  assets,
  exit,
  error,
  pin,
  togglePin,
  blocked,
  onSelection,
  fitOnOpen,
}: Props) {
  const stage = useRef<HTMLDivElement>(null);
  const [size, resize] = useState({ w: 0, h: 0 });
  const [board, set] = useState<Board>({
    id,
    name: "",
    viewport_json: "",
    global_grayscale: false,
    items: [],
  });
  const [view, look] = useState<View>({ x: 0, y: 0, k: 1 });
  const [ids, select] = useState<string[]>([]),
    [playing, play] = useState<string>();
  const pointerPosRef = useRef<{ x: number; y: number } | null>(null);
  const [picker, search] = useState<{
      x: number;
      y: number;
      world: { x: number; y: number };
    }>(),
    [edit, write] = useState<string>();
  const [crop, trim] = useState<Crop>(),
    [box, marquee] = useState<Box>();
  const [menu, popup] = useState<{ x: number; y: number }>(),
    [query, filter] = useState("");
  const past = useRef<Board[]>([]),
    future = useRef<Board[]>([]);
  const space = useRef(false),
    gesture = useRef<((e: PointerEvent, done: boolean) => void) | null>(null);
  const pending = useRef<Board | null>(null);
  const map = useMemo(() => new Map(assets.map((a) => [a.id, a])), [assets]);
  const items = board.items.filter((b) => !b.asset_id || map.has(b.asset_id));
  const selected = items.filter((b) => ids.includes(b.id)),
    one = selected[0];
  const previous = useRef<string[]>([]);
  useEffect(() => {
    const refs = board.items
      .filter((b) => ids.includes(b.id))
      .flatMap((b) => (b.asset_id ? [b.asset_id] : []));
    const next = [...new Set(refs)];
    if (
      next.length !== previous.current.length ||
      next.some((id, i) => id !== previous.current[i])
    ) {
      previous.current = next;
      onSelection(next);
    }
  }, [board.items, ids, onSelection]);
  const { k } = view;
  function openPicker(anchor = pointerPosRef.current) {
    const r = stage.current!.getBoundingClientRect();
    const x = anchor?.x ?? r.left + r.width / 2;
    const y = anchor?.y ?? r.top + r.height / 2;
    search({ x, y, world: point(x - r.left, y - r.top) });
  }
  function point(x: number, y: number) {
    return { x: (x - view.x) / k, y: (y - view.y) / k };
  }
  function fit(all = items) {
    if (!all.length) return look({ x: 0, y: 0, k: 1 });
    const b = bounds(all),
      w = stage.current!.clientWidth,
      h = stage.current!.clientHeight;
    const scale = clamp(
      Math.min((w - 40) / b.width, (h - 40) / b.height),
      0.05,
      8,
    );
    look({
      k: scale,
      x: w / 2 - (b.x + b.width / 2) * scale,
      y: h / 2 - (b.y + b.height / 2) * scale,
    });
  }
  useEffect(() => {
    const el = stage.current!;
    const observer = new ResizeObserver(() =>
      resize({ w: el.clientWidth, h: el.clientHeight }),
    );
    observer.observe(el);
    let live = true;
    detail(id)
      .then((b) => {
        if (!live) return;
        const v = JSON.parse(b.viewport_json);
        if (v.k && !fitOnOpen) look(v);
        else fit(b.items);
        set(b);
      })
      .catch((e) => error(String(e)));
    function flush() {
      if (pending.current) {
        save(pending.current, error);
        pending.current = null;
      }
    }
    window.addEventListener("pagehide", flush);
    return () => {
      live = false;
      observer.disconnect();
      window.removeEventListener("pagehide", flush);
      flush();
    };
  }, [id, error, fitOnOpen]);
  useEffect(() => {
    if (!board.viewport_json) return;
    pending.current = { ...board, viewport_json: JSON.stringify(view) };
    const timer = setTimeout(() => {
      if (pending.current) {
        save(pending.current, error);
        pending.current = null;
      }
    }, 300);
    return () => clearTimeout(timer);
  }, [board, view, error]);
  function commit(next: Board) {
    past.current = [...past.current.slice(-79), board];
    future.current = [];
    set(next);
  }
  function update(next: Item[]) {
    commit({ ...board, items: next });
  }
  function undo(redo = false) {
    const [from, to] = redo ? [future, past] : [past, future];
    const b = from.current.pop();
    if (b) {
      to.current.push(board);
      set(b);
      select([]);
      trim(undefined);
      write(undefined);
    }
  }
  function insert(a?: Asset, p = point(size.w / 2, size.h / 2)) {
    const b = item(
      p.x,
      p.y,
      Math.max(0, ...items.map((i) => i.z_index)) + 1,
      a,
    );
    b.x -= b.width / 2;
    b.y -= b.height / 2;
    while (
      items.some((i) => Math.abs(i.x - b.x) < 1 && Math.abs(i.y - b.y) < 1)
    ) {
      b.x += 20 / k;
      b.y += 20 / k;
    }
    update([...items, b]);
    select([b.id]);
    if (!a) write(b.id);
  }
  function transform(fn: (b: Item) => Item) {
    update(items.map((b) => (ids.includes(b.id) ? fn(b) : b)));
  }
  function action(name: string) {
    popup(undefined);
    if (name === "引用素材" && menu) {
      const r = stage.current!.getBoundingClientRect();
      return openPicker({ x: r.left + menu.x, y: r.top + menu.y });
    }
    if (name === "便签")
      return insert(undefined, menu ? point(menu.x, menu.y) : undefined);
    if (name === "紧密排布") {
      const group = selected.length > 1 ? selected : items;
      if (!group.length) return;
      const { x, y } = bounds(group);
      update([
        ...items.filter((b) => !group.includes(b)),
        ...pack(group, x, y),
      ]);
      return;
    }
    if (!one) return;
    if (name === "移除") {
      update(items.filter((b) => !ids.includes(b.id)));
      select([]);
      return;
    }
    if (name === "裁切") {
      if (one.kind === "image" && selected.length === 1) trim({ ...full });
      return;
    }
    const r = bounds(selected);
    const order = items.slice().sort((a, b) => a.z_index - b.z_index);
    if (name === "置顶" || name === "置底") {
      order.sort(
        (a, b) =>
          (Number(ids.includes(a.id)) - Number(ids.includes(b.id))) *
          (name === "置顶" ? 1 : -1),
      );
      update(order.map((b, i) => ({ ...b, z_index: i })));
      return;
    }
    transform((b) => {
      switch (name) {
        case "翻转":
          return b.kind === "note" ? b : { ...b, flip_x: !b.flip_x };
        case "去色":
          return { ...b, grayscale: !b.grayscale };
        case "重置裁切": {
          if (!b.crop_json) return b;
          const c: Crop = JSON.parse(b.crop_json);
          const width = b.width / c.w,
            height = b.height / c.h;
          return {
            ...b,
            x: b.x - (b.flip_x ? 1 - c.x - c.w : c.x) * width,
            y: b.y - c.y * height,
            width,
            height,
            crop_json: null,
          };
        }
        case "等宽":
          return {
            ...b,
            width: one.width,
            height: (b.height * one.width) / b.width,
          };
        case "等高":
          return {
            ...b,
            height: one.height,
            width: (b.width * one.height) / b.height,
          };
        default: {
          const i = align.indexOf(name);
          return i < 3
            ? { ...b, x: r.x + ((r.width - b.width) * i) / 2 }
            : { ...b, y: r.y + ((r.height - b.height) * (i - 3)) / 2 };
        }
      }
    });
  }
  function confirmCrop() {
    if (!crop || !one) return;
    const { x, y, w, h } = crop;
    const old: Crop = JSON.parse(one.crop_json || "null") ?? full;
    const c = {
      x: old.x + (one.flip_x ? 1 - x - w : x) * old.w,
      y: old.y + y * old.h,
      w: w * old.w,
      h: h * old.h,
    };
    transform((b) => ({
      ...b,
      x: b.x + x * b.width,
      y: b.y + y * b.height,
      width: b.width * w,
      height: b.height * h,
      crop_json: JSON.stringify(c),
    }));
    trim(undefined);
  }
  useEffect(() => {
    function down(e: KeyboardEvent) {
      if (stage.current?.closest("[inert]")) return;
      if (
        blocked ||
        e.target instanceof HTMLSelectElement ||
        e.target instanceof HTMLInputElement ||
        e.target instanceof HTMLTextAreaElement
      ) {
        if (e.key === "Escape" && !blocked) {
          search(undefined);
          popup(undefined);
          if (e.target instanceof HTMLTextAreaElement) e.target.blur();
        }
        return;
      }
      const key = e.key.toLowerCase(),
        ctrl = e.ctrlKey || e.metaKey;
      if (key === "escape") {
        if (crop) trim(undefined);
        else if (picker) search(undefined);
        else if (menu) popup(undefined);
        else exit();
        return;
      }
      if (gesture.current || picker || !board.viewport_json) return;
      if (crop) {
        if (key === "enter") confirmCrop();
        return;
      }
      if (key === " ") {
        space.current = true;
        e.preventDefault();
        return;
      }
      if (ctrl && ["p", "f", "z", "y"].includes(key)) {
        e.preventDefault();
        if (key === "f") openPicker();
        else if (key === "p") action("紧密排布");
        else undo(key === "y" || e.shiftKey);
      } else if (!ctrl) {
        const cmd: Record<string, string> = {
          g: "去色",
          h: "翻转",
          c: "裁切",
          delete: "移除",
        };
        if (cmd[key]) action(cmd[key]);
      }
    }
    function up(e: KeyboardEvent) {
      if (e.code === "Space") space.current = false;
    }
    function blur() {
      space.current = false;
    }
    window.addEventListener("keydown", down);
    window.addEventListener("keyup", up);
    window.addEventListener("blur", blur);
    return () => {
      window.removeEventListener("keydown", down);
      window.removeEventListener("keyup", up);
      window.removeEventListener("blur", blur);
    };
  });
  function start(e: PointerEvent<HTMLDivElement>) {
    if (gesture.current || !board.viewport_json) return;
    const el = e.target as HTMLElement;
    if (el.closest("button,textarea,input")) return;
    search(undefined);
    popup(undefined);
    if (document.activeElement instanceof HTMLTextAreaElement) {
      document.activeElement.blur();
      return;
    }
    if (
      document.activeElement instanceof HTMLInputElement ||
      document.activeElement instanceof HTMLSelectElement
    )
      document.activeElement.blur();
    e.preventDefault();
    const root = e.currentTarget,
      r = root.getBoundingClientRect(),
      x = e.clientX,
      y = e.clientY;
    const p = point(x - r.left, y - r.top);
    const hit = el.closest<HTMLElement>("[data-item]")?.dataset.item;
    const b = items.find((i) => i.id === hit);
    const handle = el.dataset.handle;
    const pan = e.button !== 0 || space.current;
    if (crop && !pan && !handle) return;
    (b && !pan && !handle ? el : root).setPointerCapture(e.pointerId);
    let group = ids;
    if (!pan && !handle) {
      group = b
        ? e.ctrlKey
          ? ids.includes(b.id)
            ? ids.filter((i) => i !== b.id)
            : [...ids, b.id]
          : ids.includes(b.id)
            ? ids
            : [b.id]
        : e.ctrlKey
          ? ids
          : [];
      select(group);
    }
    let moved = false;
    gesture.current = (event, done) => {
      const dx = event.clientX - x,
        dy = event.clientY - y;
      if (!moved && Math.hypot(dx, dy) <= 4) {
        if (done && e.button === 2 && !crop) {
          select(b ? (ids.includes(b.id) ? ids : [b.id]) : []);
          filter("");
          popup({ x: x - r.left, y: y - r.top });
        } else if (done && b && !pan && !e.ctrlKey && !handle) select([b.id]);
        return;
      }
      moved = true;
      if (pan) {
        look({ ...view, x: view.x + dx, y: view.y + dy });
        return;
      }
      const u = dx / k,
        v = dy / k;
      if (!b) {
        const rect = {
          x: p.x + Math.min(u, 0),
          y: p.y + Math.min(v, 0),
          width: Math.abs(u),
          height: Math.abs(v),
        };
        marquee(done ? undefined : rect);
        select([
          ...new Set([
            ...group,
            ...items
              .filter(
                (i) =>
                  i.x + i.width >= rect.x &&
                  i.x <= rect.x + rect.width &&
                  i.y + i.height >= rect.y &&
                  i.y <= rect.y + rect.height,
              )
              .map((i) => i.id),
          ]),
        ]);
        return;
      }
      if (crop && handle) {
        const l = crop.x,
          t = crop.y,
          right = l + crop.w,
          bottom = t + crop.h;
        const nx = handle.includes("w")
            ? clamp(l + u / b.width, 0, right - 0.02)
            : l,
          ny = handle.includes("n")
            ? clamp(t + v / b.height, 0, bottom - 0.02)
            : t;
        trim({
          x: nx,
          y: ny,
          w:
            (handle.includes("e")
              ? clamp(right + u / b.width, l + 0.02, 1)
              : right) - nx,
          h:
            (handle.includes("s")
              ? clamp(bottom + v / b.height, t + 0.02, 1)
              : bottom) - ny,
        });
        return;
      }
      const next = items.map((i) => {
        if (!handle)
          return group.includes(i.id) ? { ...i, x: i.x + u, y: i.y + v } : i;
        if (i !== b) return i;
        const west = handle.includes("w"),
          north = handle.includes("n");
        const factor = Math.max(
          0.02,
          1 +
            ((west ? -u : u) * i.width + (north ? -v : v) * i.height) /
              (i.width ** 2 + i.height ** 2),
        );
        return {
          ...i,
          x: i.x + (west ? i.width * (1 - factor) : 0),
          y: i.y + (north ? i.height * (1 - factor) : 0),
          width: i.width * factor,
          height: i.height * factor,
        };
      });
      if (done) update(next);
      else set({ ...board, items: next });
    };
  }
  function finish(e: PointerEvent) {
    gesture.current?.(e, true);
    gesture.current = null;
  }
  const commands = [
    "引用素材",
    "便签",
    "紧密排布",
    ...(one ? tools : []),
    ...(selected.length > 1 ? align : []),
  ];
  return (
    <div className="studio relative flex flex-col flex-1 min-w-0">
      <div className="h-11 shrink-0 flex items-center gap-1.5 px-2 overflow-x-auto whitespace-nowrap border-b border-white/10 bg-[#1b1b20]">
        <Tool label="返回资产库 (Esc)" path="M20 12H4m7-7-7 7 7 7" run={exit} />
        {!board.viewport_json ? null : crop ? (
          <>
            <button onClick={confirmCrop}>确认裁切</button>
            <button onClick={() => trim(undefined)}>取消</button>
          </>
        ) : (
          <>
            <Tool
              label="引用素材 (Ctrl+F)"
              path="M12 4v16M4 12h16"
              run={(e) => {
                const r = e.currentTarget.getBoundingClientRect();
                openPicker({ x: r.left, y: r.bottom + 8 });
              }}
            />
            <Tool
              label="便签"
              path="M4 4h16v10l-6 6H4zM14 20v-6h6M8 9h7"
              run={() => insert()}
            />
            <Tool
              label="适配全部"
              path="M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6M8 8h8v8H8z"
              run={() => fit()}
            />
            <button
              className="font-mono text-zinc-400"
              title="重置适配"
              aria-label="重置适配"
              onClick={() => fit()}
            >
              {Math.round(k * 100)}%
            </button>
            <Tool
              label="紧密排布 (Ctrl+P)"
              path="M3 3h7v11H3zM14 3h7v6h-7zM3 18h7v3H3zM14 13h7v8h-7z"
              run={() => action("紧密排布")}
            />
            <Tool
              label="全局黑白"
              path="M12 3a9 9 0 1 0 0 18 9 9 0 1 0 0-18v18M9 6v12M6 9v6"
              active={board.global_grayscale}
              run={() =>
                commit({ ...board, global_grayscale: !board.global_grayscale })
              }
            />
            <Tool
              label="撤销 (Ctrl+Z)"
              path="M9 4 3 10l6 6M3 10h11q7 0 7 9"
              run={() => undo()}
            />
            <Tool
              label="重做 (Ctrl+Y)"
              path="M15 4l6 6-6 6M21 10H10q-7 0-7 9"
              run={() => undo(true)}
            />
            <Tool
              label="置顶窗口"
              path="M6 3h12M8 3v7l-4 5h16l-4-5V3M12 15v7"
              active={pin}
              run={togglePin}
            />
          </>
        )}
      </div>
      <div
        className="relative flex-1 overflow-hidden touch-none bg-[#121315]"
        ref={stage}
        onContextMenu={(e) => e.preventDefault()}
        onWheel={(e) => {
          if (!gesture.current && !edit) {
            const r = e.currentTarget.getBoundingClientRect();
            look((v) =>
              zoomAt(
                v,
                e.clientX - r.left,
                e.clientY - r.top,
                v.k * Math.exp(-e.deltaY * 0.0015),
              ),
            );
          }
        }}
        onPointerDown={start}
        onPointerMove={(e) => {
          pointerPosRef.current = { x: e.clientX, y: e.clientY };
          gesture.current?.(e, false);
        }}
        onPointerUp={finish}
        onPointerCancel={finish}
        onLostPointerCapture={finish}
        onDoubleClick={(e) => {
          if (!(e.target as HTMLElement).closest("[data-item]") && !crop)
            openPicker({ x: e.clientX, y: e.clientY });
        }}
      >
        <div className="absolute inset-0 isolate pointer-events-none">
          {items.map((b) => {
            const left = b.x * k + view.x,
              top = b.y * k + view.y,
              width = b.width * k,
              height = b.height * k;
            if (
              left > size.w + 120 ||
              top > size.h + 120 ||
              left + width < -120 ||
              top + height < -120
            )
              return null;
            const a = map.get(b.asset_id ?? ""),
              chosen = ids.includes(b.id);
            const c: Crop = b.crop_json ? JSON.parse(b.crop_json) : full;
            const frame = crop && chosen ? crop : full;
            return (
              <div
                key={b.id}
                data-item={b.id}
                className="group absolute pointer-events-auto"
                style={{
                  left,
                  top,
                  width,
                  height,
                  zIndex: b.z_index,
                  outline: chosen ? "1px solid #60a5fa" : "",
                }}
              >
                <div
                  className="absolute inset-0 overflow-hidden"
                  style={{
                    filter:
                      b.grayscale || board.global_grayscale
                        ? "grayscale(100%)"
                        : undefined,
                    transform: b.flip_x ? "scaleX(-1)" : undefined,
                  }}
                >
                  {a ? (
                    <div
                      className="absolute pointer-events-none"
                      style={{
                        left: (-100 * c.x) / c.w + "%",
                        top: (-100 * c.y) / c.h + "%",
                        width: 100 / c.w + "%",
                        height: 100 / c.h + "%",
                      }}
                    >
                      <Media
                        a={a}
                        large={Math.max(width / c.w, height / c.h) > 520}
                        playing={playing === b.id}
                      />
                    </div>
                  ) : edit === b.id ? (
                    <textarea
                      autoFocus
                      className="bg-zinc-800 size-full p-2"
                      defaultValue={b.note_text}
                      onBlur={(e) => {
                        write(undefined);
                        if (e.target.value !== b.note_text)
                          update(
                            items.map((i) =>
                              i === b ? { ...b, note_text: e.target.value } : i,
                            ),
                          );
                      }}
                    />
                  ) : (
                    <div
                      className="size-full whitespace-pre-wrap break-words bg-zinc-800"
                      style={{ fontSize: 18 * k, padding: 12 * k }}
                      onDoubleClick={() => write(b.id)}
                    >
                      {b.note_text || "双击编辑"}
                    </div>
                  )}
                </div>
                {a?.fileType === "video" && (
                  <button
                    className={
                      "absolute right-1 bottom-1 bg-black/70 " +
                      (chosen || playing === b.id
                        ? ""
                        : "opacity-0 group-hover:opacity-100")
                    }
                    onClick={() => play(playing === b.id ? undefined : b.id)}
                  >
                    {playing === b.id ? "Ⅱ" : "▶"}
                  </button>
                )}
                {chosen && (
                  <div
                    className="absolute pointer-events-none"
                    style={{
                      left: frame.x * width,
                      top: frame.y * height,
                      width: frame.w * width,
                      height: frame.h * height,
                      outline: crop ? "2px solid white" : "",
                    }}
                  >
                    {(crop ? edges : corners).map((h) => (
                      <span
                        key={h}
                        data-handle={h}
                        className="absolute size-2.5 bg-white border border-blue-500 pointer-events-auto"
                        style={{
                          left: h.includes("w")
                            ? 0
                            : h.includes("e")
                              ? "100%"
                              : "50%",
                          top: h.includes("n")
                            ? 0
                            : h.includes("s")
                              ? "100%"
                              : "50%",
                          transform: "translate(-50%,-50%)",
                          cursor: h + "-resize",
                        }}
                      />
                    ))}
                  </div>
                )}
              </div>
            );
          })}
        </div>
        {box && (
          <div
            className="absolute border border-blue-400 bg-blue-400/10 pointer-events-none"
            style={{
              left: box.x * k + view.x,
              top: box.y * k + view.y,
              width: box.width * k,
              height: box.height * k,
            }}
          />
        )}
        {menu && (
          <div
            className="absolute bg-zinc-900 rounded-lg border border-white/10 p-1 w-40 max-h-full overflow-auto"
            style={{
              left: Math.max(0, Math.min(size.w - 160, menu.x)),
              top: Math.max(0, Math.min(size.h - 450, menu.y)),
              maxHeight: Math.min(450, size.h),
            }}
            onPointerDown={(e) => e.stopPropagation()}
            onWheel={(e) => e.stopPropagation()}
          >
            <input
              className="p-2 w-full"
              autoFocus
              placeholder="搜索..."
              value={query}
              onChange={(e) => filter(e.target.value)}
            />
            {commands
              .filter((n) => matchesPinyinText(n, query))
              .map((n) => (
                <button
                  key={n}
                  className="block w-full text-left"
                  onClick={() => action(n)}
                >
                  {n}
                </button>
              ))}
          </div>
        )}
      </div>
      {picker && (
        <Picker
          assets={assets}
          anchor={picker}
          pick={(a) => {
            insert(a, picker.world);
            search(undefined);
          }}
          close={() => search(undefined)}
        />
      )}
    </div>
  );
}
