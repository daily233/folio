import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { append, type Board } from "../lib/boards";
import { isTauriEnv } from "../lib/tauri";
import type { Asset } from "../types/vault";
import type { ContextMenuState } from "./ContextMenu";
import { CompareViewer, Picker } from "./CompareViewer";
import { InfiniteBoard } from "./InfiniteBoard";

export function useStudio(
  root: string | undefined,
  assets: Asset[],
  selected: Asset[],
  menu: (m: ContextMenuState) => void,
  clear: () => void,
  error: (s: string) => void,
) {
  const [boards, list] = useState<Board[]>([]),
    [active, open] = useState<string>();
  const [pair, compare] = useState<Asset[]>(),
    [first, choose] = useState<Asset>();
  const [batch, send] = useState<Asset[]>(),
    [dialog, ask] = useState<{ name: string; id?: string; remove?: boolean }>();
  const [boardIds, selectAssets] = useState<string[]>([]);
  const [fitOnOpen, fit] = useState(false);
  const [pin, pinned] = useState(false);
  function exit() {
    open(undefined);
    compare(undefined);
    choose(undefined);
    send(undefined);
    ask(undefined);
  }
  const report = (e: unknown) => error(String(e));
  useEffect(() => {
    exit();
    list([]);
    let live = true;
    if (root && isTauriEnv())
      void invoke<Board[]>("list_boards")
        .then((b) => {
          if (live) list(b);
        })
        .catch(report);
    return () => {
      live = false;
    };
  }, [root]);
  useEffect(() => {
    if (!active && pin)
      void getCurrentWindow()
        .setAlwaysOnTop(false)
        .then(() => pinned(false))
        .catch(report);
  }, [active, pin]);
  useEffect(() => {
    if (!first && !batch && !dialog) return;
    function key(e: KeyboardEvent) {
      if (e.key === "Escape") {
        ask(undefined);
        send(undefined);
        choose(undefined);
      }
    }
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  function enter(id: string) {
    exit();
    clear();
    fit(!!batch);
    selectAssets([]);
    open(id);
  }
  async function add(id: string) {
    if (batch) await append(id, batch);
    enter(id);
  }
  async function submit() {
    if (!dialog) return;
    const { id, remove } = dialog,
      name = dialog.name.trim();
    if (remove) {
      await invoke("delete_board", { id });
      if (active === id) open(undefined);
    } else if (name) {
      if (id) await invoke("rename_board", { id, name });
      else await add(await invoke<string>("create_board", { name }));
    } else return;
    ask(undefined);
    list(await invoke<Board[]>("list_boards"));
  }
  const create = () => ask({ name: "新画布" });
  const sidebar = (
    <div className="studio border-t border-white/10 pt-2">
      <div className="flex items-center justify-between px-2 text-zinc-400">
        画布<button onClick={create}>＋ 新建画布</button>
      </div>
      {boards.map(({ id, name }) => (
        <button
          className="w-full text-left truncate"
          key={id}
          aria-pressed={id === active}
          onClick={() => {
            if (active !== id) enter(id);
          }}
          onContextMenu={(e) => {
            e.preventDefault();
            e.stopPropagation();
            menu({
              x: e.clientX,
              y: e.clientY,
              actions: [
                {
                  id: "rename",
                  group: 1,
                  label: "重命名",
                  action: () => ask({ id, name }),
                },
                {
                  id: "delete",
                  group: 2,
                  label: "删除画布",
                  danger: true,
                  action: () => ask({ id, name, remove: true }),
                },
              ],
            });
          }}
        >
          {name}
        </button>
      ))}
    </div>
  );
  const overlay =
    dialog || batch ? (
      <div
        className="studio absolute z-40 inset-0 bg-black/30 grid place-items-center"
        onMouseDown={(e) => {
          if (e.target === e.currentTarget) {
            ask(undefined);
            send(undefined);
          }
        }}
      >
        <div className="bg-zinc-900 border border-white/10 p-3 rounded-lg max-h-full overflow-auto max-w-full">
          {dialog ? (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                void submit().catch(report);
              }}
            >
              {dialog.remove ? (
                "删除画布「" + dialog.name + "」？"
              ) : (
                <input
                  className="p-2"
                  autoFocus
                  onFocus={(e) => e.target.select()}
                  value={dialog.name}
                  onChange={(e) => ask({ ...dialog, name: e.target.value })}
                />
              )}
              <button type="button" onClick={() => ask(undefined)}>
                取消
              </button>
              <button>{dialog.remove ? "删除" : "确定"}</button>
            </form>
          ) : (
            <>
              <button onClick={create}>＋ 新建画布</button>
              {boards.map((b) => (
                <button
                  className="block"
                  key={b.id}
                  onClick={() => void add(b.id).catch(report)}
                >
                  {b.name}
                </button>
              ))}
            </>
          )}
        </div>
      </div>
    ) : first ? (
      <Picker
        assets={assets.filter((a) => a.id !== first.id)}
        kind={first.fileType}
        close={() => choose(undefined)}
        pick={(b) => {
          clear();
          compare([first, b]);
          choose(undefined);
        }}
      />
    ) : null;
  const center = active ? (
    <InfiniteBoard
      key={active}
      onSelection={selectAssets}
      fitOnOpen={fitOnOpen}
      id={active}
      assets={assets}
      exit={exit}
      error={error}
      pin={pin}
      togglePin={() =>
        void getCurrentWindow()
          .setAlwaysOnTop(!pin)
          .then(() => pinned(!pin))
          .catch(report)
      }
      blocked={!!overlay}
    />
  ) : pair ? (
    <CompareViewer pair={pair} assets={assets} change={compare} exit={exit} />
  ) : null;
  return {
    board: boards.find(b => b.id === active),
    boardAssets: active ? assets.filter(a => boardIds.includes(a.id)) : [],
    sidebar,
    overlay,
    center,
    busy: !!(center || overlay),
    exit,
    choose,
    send: (a: Asset) =>
      send(
        selected.some((b) => b.id === a.id)
          ? selected.filter((b) => ["image", "video"].includes(b.fileType))
          : [a],
      ),
  };
}
