import { invoke } from "@tauri-apps/api/core";
import type { Asset } from "../types/vault";
import { pack, type Box } from "./studio";
export type Item = Box & {
  id: string;
  kind: string;
  asset_id: string | null;
  z_index: number;
  flip_x: boolean;
  grayscale: boolean;
  crop_json: string | null;
  note_text: string;
};
export type Board = {
  id: string;
  name: string;
  viewport_json: string;
  global_grayscale: boolean;
  items: Item[];
};
export function item(x: number, y: number, z: number, a?: Asset): Item {
  const ratio = a?.width && a.height ? a.width / a.height : 1.6;
  return {
    id: crypto.randomUUID(),
    kind: a?.fileType ?? "note",
    asset_id: a?.id ?? null,
    x,
    y,
    width: Math.min(320, 320 * ratio),
    height: Math.min(320, 320 / ratio),
    z_index: z,
    flip_x: false,
    grayscale: false,
    crop_json: null,
    note_text: "",
  };
}
// Keep a quick reopen behind the previous editor's final save.
let writes = Promise.resolve();
export function save(board: Board, error: (s: string) => void) {
  writes = writes
    .then(() => invoke<void>("save_board_state", { board }))
    .catch((e) => error(String(e)));
}
export async function detail(id: string) {
  await writes;
  return invoke<Board>("get_board_detail", { id });
}
export async function append(id: string, assets: Asset[]) {
  const { items } = await detail(id);
  const x = Math.max(-12, ...items.map((b) => b.x + b.width)) + 12;
  const z = Math.max(0, ...items.map((b) => b.z_index));
  await invoke("add_assets_to_board", {
    id,
    items: pack(
      assets.map((a, i) => item(0, 0, z + i + 1, a)),
      x,
      0,
    ),
  });
}
