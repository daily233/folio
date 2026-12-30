use gpui::*;
pub struct Icons;
impl AssetSource for Icons {
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
    fn load(&self, path: &str) -> anyhow::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        let data: &'static [u8] = match path {
            "lines-all" => include_bytes!("../icons/lines-all.svg"),
            "lines-compact" => include_bytes!("../icons/lines-compact.svg"),
            "lines-hidden" => include_bytes!("../icons/lines-hidden.svg"),
            "expand-output" => include_bytes!("../icons/expand-output.svg"),
            "nodes" => include_bytes!("../icons/nodes.svg"),
            "collage" => include_bytes!("../icons/collage.svg"),
            "palette" => include_bytes!("../icons/palette.svg"),
            "depth" => include_bytes!("../icons/depth.svg"),
            "crop" => include_bytes!("../icons/crop.svg"),
            "flip" => include_bytes!("../icons/flip.svg"),
            "grayscale" => include_bytes!("../icons/grayscale.svg"),
            "align-left" => include_bytes!("../icons/align-left.svg"),
            "align-center-h" => include_bytes!("../icons/align-center-h.svg"),
            "align-right" => include_bytes!("../icons/align-right.svg"),
            "align-top" => include_bytes!("../icons/align-top.svg"),
            "align-center-v" => include_bytes!("../icons/align-center-v.svg"),
            "align-bottom" => include_bytes!("../icons/align-bottom.svg"),
            "arrange-row" => include_bytes!("../icons/arrange-row.svg"),
            "arrange-col" => include_bytes!("../icons/arrange-col.svg"),
            "layer-top" => include_bytes!("../icons/layer-top.svg"),
            "layer-bottom" => include_bytes!("../icons/layer-bottom.svg"),
            "import" => include_bytes!("../icons/import.svg"),
            "note" => include_bytes!("../icons/note.svg"),
            "focus-item" => include_bytes!("../icons/focus-item.svg"),
            "fit" => include_bytes!("../icons/fit.svg"),
            "reset" => include_bytes!("../icons/reset.svg"),
            "export" => include_bytes!("../icons/export.svg"),
            "arrow" => include_bytes!("../icons/arrow.svg"),
            "rect" => include_bytes!("../icons/rect.svg"),
            "eraser" => include_bytes!("../icons/eraser.svg"),
            "transparent" => include_bytes!("../icons/transparent.svg"),
            "brush" => include_bytes!("../icons/brush.svg"),
            "copy" => include_bytes!("../icons/copy.svg"),
            "play" => include_bytes!("../icons/play.svg"),
            "pause" => include_bytes!("../icons/pause.svg"),
            "repeat" => include_bytes!("../icons/repeat.svg"),
            "volume" => include_bytes!("../icons/volume.svg"),
            "mute" => include_bytes!("../icons/mute.svg"),
            "grid" => include_bytes!("../icons/grid.svg"),
            "list" => include_bytes!("../icons/list.svg"),
            "filter" => include_bytes!("../icons/filter.svg"),
            "search" => include_bytes!("../icons/search.svg"),
            "settings" => include_bytes!("../icons/settings.svg"),
            "min" => include_bytes!("../icons/min.svg"),
            "max" => include_bytes!("../icons/max.svg"),
            "restore" => include_bytes!("../icons/restore.svg"),
            "close" => include_bytes!("../icons/close.svg"),
            "left" => include_bytes!("../icons/left.svg"),
            "right" => include_bytes!("../icons/right.svg"),
            "down" => include_bytes!("../icons/down.svg"),
            "add" => include_bytes!("../icons/add.svg"),
            "all" => include_bytes!("../icons/all.svg"),
            "loose" => include_bytes!("../icons/loose.svg"),
            "cg" => include_bytes!("../icons/cg.svg"),
            "board" => include_bytes!("../icons/board.svg"),
            "image" => include_bytes!("../icons/image.svg"),
            "video" => include_bytes!("../icons/video.svg"),
            "doc" => include_bytes!("../icons/doc.svg"),
            "model3d" => include_bytes!("../icons/model3d.svg"),
            "project" => include_bytes!("../icons/project.svg"),
            "audio" => include_bytes!("../icons/audio.svg"),
            "folder" => include_bytes!("../icons/folder.svg"),
            "star" => include_bytes!("../icons/star.svg"),
            "pin" => include_bytes!("../icons/pin.svg"),
            "delete" => include_bytes!("../icons/delete.svg"),
            "open" => include_bytes!("../icons/open.svg"),
            "locate" => include_bytes!("../icons/locate.svg"),
            "minus" => include_bytes!("../icons/minus.svg"),
            "base" => include_bytes!("../icons/base.svg"),
            "letter" => include_bytes!("../icons/letter.svg"),
            "fold" => include_bytes!("../icons/fold.svg"),
            "film" => include_bytes!("../icons/film.svg"),
            "mountain" => include_bytes!("../icons/mountain.svg"),
            "playBox" => include_bytes!("../icons/playBox.svg"),
            "photos" => include_bytes!("../icons/photos.svg"),
            "book" => include_bytes!("../icons/book.svg"),
            "lamp" => include_bytes!("../icons/lamp.svg"),
            "nib" => include_bytes!("../icons/nib.svg"),
            "layers" => include_bytes!("../icons/layers.svg"),
            "tray" => include_bytes!("../icons/tray.svg"),
            "slides" => include_bytes!("../icons/slides.svg"),
            "person" => include_bytes!("../icons/person.svg"),
            "cube3d" => include_bytes!("../icons/cube3d.svg"),
            "compact" => include_bytes!("../icons/compact.svg"),
            _ => return Ok(None),
        };
        Ok(Some(std::borrow::Cow::Borrowed(data)))
    }
}
pub fn icon(n: &'static str) -> Svg {
    svg()
        .path(n)
        .text_color(rgb(0xc9cbd5))
        .size(px(16.))
        .flex_shrink_0()
}
pub fn logo() -> Div {
    div().relative().size(px(24.)).children(
        [("base", 0x1d1d22), ("letter", 0xf4f4f5), ("fold", 0x38bdf8)]
            .map(|(n, c)| icon(n).absolute().size_full().text_color(rgb(c))),
    )
}
pub const FOLDER_ICON_KEYS: [&str; 14] = [
    "folder", "film", "mountain", "playBox", "photos", "book", "lamp", "nib", "layers", "tray",
    "slides", "person", "cube3d", "audio",
];
pub const FOLDER_COLORS: [&str; 7] = [
    "#f59e0b", "#4ade80", "#60a5fa", "#a78bfa", "#ec4899", "#f87171", "#22d3ee",
];
pub fn folder(key: &str) -> Svg {
    icon(
        FOLDER_ICON_KEYS
            .iter()
            .copied()
            .find(|k| *k == key)
            .unwrap_or("folder"),
    )
}
