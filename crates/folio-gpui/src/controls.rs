use super::*;
use crate::board::archive::{EXPORT as EXPORT_BOARD, IMPORT as IMPORT_BOARD};
use folio_core::thumbnails::{self, Action};
fn is_opaque_blob(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("blob"))
}

#[core::prelude::v1::test]
fn opaque_blob_launch_guard() {
    for path in ["cache/item.blob", "item.BLOB", "item.png.bLoB"] {
        assert!(is_opaque_blob(Path::new(path)));
    }
    for path in ["item.png", "item.mp4", "item.pdf", "item.blob.jpg"] {
        assert!(!is_opaque_blob(Path::new(path)));
    }
}

impl Studio {
    pub(crate) fn open_asset_default(&mut self, path: &str) {
        if is_opaque_blob(Path::new(path)) {
            return self
                .error("无法识别的原始数据文件，不支持用默认应用直接打开，可先定位文件查看");
        }
        if let Err(e) = open::that_detached(path) {
            self.error(e);
        }
    }

    pub fn cache_action(&mut self, act: Action) {
        let root = self.library.root.clone();
        let active = root.clone();
        self.background(
            move || {
                let clear = matches!(act, Action::Clear);
                let info = thumbnails::manage(&root, act).map_err(|e| e.to_string())?;
                if clear {
                    depth::purge(depth::Purge {
                        all: true,
                        ..Default::default()
                    });
                }
                Ok(info)
            },
            move |s, v, _| {
                if s.library.root == active {
                    if s.cache.as_ref().is_none_or(|old| old.dir != v.dir) {
                        video::codecs::cache_changed();
                    }
                    s.cache = Some(v)
                }
            },
        );
    }
    fn storage(&self, cx: &Context<Self>) -> Div {
        let mut d = ui::inset().child(ui::heading("本地存储"));
        let Some(c) = &self.cache else {
            return d.child("正在读取缓存配置…");
        };
        let enabled = c.enabled;
        let dir = c.dir.clone();
        let folder = dir.clone();
        d = d
            .child(ui::toggle(
                "cache-enabled",
                "缩略图缓存",
                "图片与视频共用，清空不会移除手动封面",
                enabled,
                cx,
                move |s, _, _| s.cache_action(Action::Change(dir.clone(), !enabled)),
            ))
            .child(div().text_xs().child(format!("配置  {}", c.file.display())))
            .child(div().text_xs().child(format!("目录  {}", c.dir.display())))
            .child(
                bar()
                    .child(div().flex_1().child(format!(
                        "{} 项 · {:.1} MB",
                        c.stats.count,
                        c.stats.size_bytes as f64 / 1048576.
                    )))
                    .child(button("dir", "更改目录", cx, move |s, _, _| {
                        s.background(
                            || Ok(rfd::FileDialog::new().pick_folder()),
                            move |s, path, _| {
                                if let Some(p) = path {
                                    s.cache_action(Action::Change(p, enabled))
                                }
                            },
                        )
                    }))
                    .child(button("show-cache", "打开目录", cx, move |s, _, _| {
                        if let Err(e) = open::that_detached(&folder) {
                            s.error(e)
                        }
                    }))
                    .child(
                        button("empty", "清空缓存", cx, |s, _, _| {
                            s.cache_action(Action::Clear)
                        })
                        .text_color(rgb(0xfb7185)),
                    ),
            );
        d
    }
}
use folio_core::models::FolderNode;
use search::Index;
use std::path::Path;
#[derive(Clone)]
pub struct Menu {
    pub kind: &'static str,
    asset: Option<Arc<Asset>>,
    path: String,
    pos: Point<Pixels>,
    ids: Arc<HashSet<String>>,
    frame: Option<video::Frame>,
}
#[derive(Default, Clone)]
pub struct Filters {
    pub color: Option<search::ColorFilter>,
    pub open: bool,
    pub format: String,
    pub stars: u8,
    pub tag: String,
}
fn toggle_value<T: PartialEq + Default + Clone>(slot: &mut T, value: &T) {
    *slot = if slot == value {
        T::default()
    } else {
        value.clone()
    };
}
fn menu_ids(kind: &str, selection: &Selection, asset: Option<&str>) -> HashSet<String> {
    if kind == "素材" && asset.is_some_and(|id| selection.ids.contains(id)) {
        selection.ids.clone()
    } else {
        asset.into_iter().map(str::to_owned).collect()
    }
}
impl Filters {
    pub fn active(&self) -> bool {
        self.color.is_some() || self.stars > 0 || !self.format.is_empty() || !self.tag.is_empty()
    }
    pub fn accepts(&self, a: &Asset) -> bool {
        self.color.is_none_or(|f| f.score(&a.palette).is_some())
            && (self.format.is_empty() || a.format == self.format)
            && (self.stars == 0 || a.rating >= self.stars * 2)
            && (self.tag.is_empty() || a.tags.contains(&self.tag))
    }
}
pub(crate) fn copy(paths: Vec<String>, image: bool, fx: media::Effects) -> anyhow::Result<()> {
    let pixels = if image {
        Some(fx.original(&paths[0])?)
    } else {
        None
    };
    clipboard(pixels, &paths)
}
#[cfg(any(windows, test))]
mod bitmap;
pub fn clipboard(pixels: Option<image::RgbaImage>, paths: &[String]) -> anyhow::Result<()> {
    #[cfg(windows)]
    if let Some(buf) = pixels {
        return bitmap::write(buf);
    }
    // Keep the X11 selection owner alive even after the decoding thread exits.
    static CLIP: std::sync::OnceLock<std::sync::Mutex<arboard::Clipboard>> =
        std::sync::OnceLock::new();
    if CLIP.get().is_none() {
        let _ = CLIP.set(std::sync::Mutex::new(
            arboard::Clipboard::new().map_err(|_| anyhow::anyhow!("无法打开剪贴板，请稍后重试"))?,
        ));
    }
    let mut cb = CLIP
        .get()
        .unwrap()
        .lock()
        .map_err(|_| anyhow::anyhow!("剪贴板忙"))?;
    if let Some(buf) = pixels {
        cb.set_image(arboard::ImageData {
            width: buf.width() as usize,
            height: buf.height() as usize,
            bytes: buf.into_raw().into(),
        })
        .map_err(|_| anyhow::anyhow!("图片复制失败，请先保存为 PNG 文件"))?
    } else {
        cb.set()
            .file_list(paths)
            .map_err(|_| anyhow::anyhow!("文件复制失败，请稍后重试"))?
    }
    Ok(())
}
pub fn node<'a>(nodes: &'a [FolderNode], path: &str) -> Option<&'a FolderNode> {
    nodes.iter().find_map(|n| {
        if n.relative_path == path {
            Some(n)
        } else {
            node(&n.children, path)
        }
    })
}
impl Studio {
    pub fn folder_dialog(
        &mut self,
        path: &str,
        edit: bool,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.bars.folder = Default::default();
        let existing = node(&self.library.folders, path);
        let target = existing.filter(|_| edit);
        if edit && target.is_none() {
            self.error("找不到文件夹");
            return;
        }
        let change = FolderChange {
            id: target.map(|f| f.id.clone()),
            parent: if edit {
                path.rsplit_once('/').map_or("", |p| p.0)
            } else {
                path
            }
            .into(),
            name: target.map(|f| f.name.clone()).unwrap_or_default(),
            icon: existing.map_or("folder", |f| f.icon.as_str()).into(),
            color: existing.map_or("#60a5fa", |f| f.color.as_str()).into(),
        };
        self.folder_name.update(cx, |i, cx| {
            i.set_value(change.name.clone(), w, cx);
            i.focus(w, cx)
        });
        self.folder_edit = Some(change);
    }
    pub fn submit_folder(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(mut change) = self.folder_edit.clone() else {
            return;
        };
        change.name = self.folder_name.read(cx).value().trim().to_owned();
        if !folio_core::drive::valid_component(&change.name) {
            self.error("请输入有效的文件夹名称");
            return;
        }
        if let Some(f) = node(&self.library.folders, &change.relative())
            && Some(&f.id) != change.id.as_ref()
        {
            self.error("该名称已存在");
            return;
        }
        if let Some(parent) = node(&self.library.folders, &change.parent) {
            self.collapsed.remove(&parent.id);
        }
        self.send(Command::Folder(change));
        self.folder_edit = None;
        w.focus(&self.focus);
    }
    pub fn folder_panel(&self, change: &FolderChange, cx: &Context<Self>) -> Div {
        let mut draft = change.clone();
        draft.name = self.folder_name.read(cx).value().trim().to_string();
        if draft.name.is_empty() {
            draft.name = "新分类".into()
        }
        let rel = draft.relative();
        let drive = self
            .db
            .as_ref()
            .and_then(|db| db.get_drive_config().ok())
            .map(|c| c.root_folder_name)
            .unwrap_or_default();
        let tint = |v: &str| u32::from_str_radix(v.trim_start_matches('#'), 16).unwrap_or(0x60a5fa);
        let mut choices = ui::inset().child(ui::heading("分类图标"));
        for group in icons::FOLDER_ICON_KEYS.chunks(7) {
            let mut row = bar().gap_2();
            for &key in group {
                row = row.child(
                    button(
                        SharedString::from(format!("folder-{key}")),
                        "",
                        cx,
                        move |s, _, _| {
                            if let Some(d) = &mut s.folder_edit {
                                d.icon = key.into()
                            }
                        },
                    )
                    .flex_1()
                    .h(px(38.))
                    .justify_center()
                    .child(icon(key).size(px(19.)).text_color(rgb(tint(&draft.color))))
                    .when(key == draft.icon, |b| {
                        b.bg(rgba(0x38bdf820))
                            .border_1()
                            .border_color(rgb(0x38bdf8))
                    }),
                );
            }
            choices = choices.child(row)
        }
        let mut palette = bar().gap_2();
        for color in icons::FOLDER_COLORS {
            palette = palette.child(
                button(color, "", cx, move |s, _, _| {
                    if let Some(d) = &mut s.folder_edit {
                        d.color = color.into()
                    }
                })
                .flex_1()
                .justify_center()
                .child(
                    div()
                        .size(px(20.))
                        .rounded_full()
                        .bg(rgb(tint(color)))
                        .when(draft.color == color, |d| {
                            d.border_2().border_color(rgb(0xffffff))
                        }),
                ),
            );
        }
        let edit = draft.id.is_some();
        let mut paths = ui::inset().gap_1();
        for (title, path) in [
            ("本地", self.library.root.join(&rel).display().to_string()),
            ("云端", format!("{drive}/{rel}")),
        ] {
            paths = paths.child(
                bar()
                    .child(ui::heading(title).w(px(36.)))
                    .child(div().flex_1().min_w_0().text_xs().child(path)),
            );
        }
        let card = stack()
            .id("folder-panel")
            .w(px(448.))
            .max_h(px(530.))
            .occlude()
            .bg(rgb(0x1e1e24))
            .rounded_xl()
            .shadow_2xl()
            .border_1()
            .border_color(rgba(0xffffff1a))
            .p_4()
            .gap_3()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                bar()
                    .gap_2()
                    .child(icons::folder(&draft.icon).text_color(rgb(tint(&draft.color))))
                    .child(if edit {
                        "编辑分类文件夹"
                    } else if draft.parent.is_empty() {
                        "新建分类文件夹"
                    } else {
                        "新建子文件夹"
                    }),
            )
            .child(Input::new(&self.folder_name))
            .child(paths)
            .child(choices.child(ui::heading("图标颜色")).child(palette))
            .child(
                bar()
                    .justify_end()
                    .child(button("cancel-folder", "取消", cx, |s, _, _| {
                        s.folder_edit = None
                    }))
                    .child(ui::primary(button(
                        "save-folder",
                        if edit {
                            "保存更改"
                        } else {
                            "创建文件夹"
                        },
                        cx,
                        |s, w, cx| s.submit_folder(w, cx),
                    ))),
            );
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000099))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    s.folder_edit = None;
                    w.focus(&s.focus);
                    cx.notify()
                }),
            )
            .child(ui::vertical(
                stack().w(px(448.)).max_h(px(530.)),
                &self.bars.folder,
                card,
            ))
    }
    pub fn copy_asset(&self, a: &Asset, original: bool) {
        let mut paths = vec![a.abs_path.clone()];
        if let Some(b) = &self.board.active {
            paths.extend(
                b.items
                    .iter()
                    .filter(|i| {
                        self.board.selected.ids.contains(&i.id) && board::external::external(i)
                    })
                    .filter_map(|i| board::external::resolve(i, &self.library))
                    .filter(|v| v.id != a.id)
                    .map(|v| v.abs_path.clone()),
            );
            let ids: HashSet<_> = b
                .items
                .iter()
                .filter(|i| self.board.selected.ids.contains(&i.id))
                .filter_map(|i| i.asset_id.as_ref())
                .collect();
            paths.extend(
                self.library
                    .assets
                    .iter()
                    .filter(|v| v.id != a.id && ids.contains(&v.id))
                    .map(|v| v.abs_path.clone()),
            );
        }
        let image = original && a.file_type == "image" && paths.len() == 1;
        let fx = self
            .board
            .active
            .as_ref()
            .and_then(|b| {
                b.items
                    .iter()
                    .find(|i| {
                        Some(&i.id) == self.board.selected.current.as_ref()
                            && (board::external::external(i) || i.asset_id.as_ref() == Some(&a.id))
                    })
                    .map(|i| media::Effects::from_item(i, b.global_grayscale))
            })
            .unwrap_or_default();
        let multiple = paths.len() > 1;
        self.background(
            move || copy(paths, image, fx).map_err(|e| e.to_string()),
            move |s, _, _| {
                s.toast = Some((
                    if image {
                        "已复制原图"
                    } else if multiple {
                        "已复制所选原文件"
                    } else if original {
                        "非图片，已复制文件"
                    } else {
                        "已复制文件"
                    },
                    std::time::Instant::now(),
                ));
            },
        );
    }
    pub fn paths(&self) -> Vec<(String, String)> {
        fn visit(nodes: &[FolderNode], out: &mut Vec<(String, String)>) {
            for node in nodes {
                out.push((node.relative_path.clone(), node.id.clone()));
                visit(&node.children, out)
            }
        }
        let mut result = vec![(String::new(), String::new())];
        visit(&self.library.folders, &mut result);
        result
    }
    pub fn choose(&mut self, path: String, cx: &mut Context<Self>) {
        let mode = self.modes.0;
        cx.spawn(async move |view, cx| {
            if let Some(files) = rfd::AsyncFileDialog::new().pick_files().await {
                let _ = view.update(cx, |s, cx| {
                    s.send(Command::Import(
                        path,
                        files
                            .iter()
                            .map(|f| f.path().to_string_lossy().into_owned())
                            .collect(),
                        mode,
                    ));
                    cx.notify()
                });
            }
        })
        .detach();
    }
    pub fn menu(
        &mut self,
        kind: &'static str,
        asset: Option<Arc<Asset>>,
        path: String,
        pos: Point<Pixels>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if kind == "重命名"
            && self.right
            && self.board.active.is_none()
            && asset.as_ref().is_some_and(|a| a.id == self.editing)
        {
            self.popup = None;
            self.start_rename(w, cx);
            return;
        }
        self.bars.menu = Default::default();
        self.bars.peers = Default::default();
        let value = if kind == "重命名" {
            asset.as_ref().unwrap().name.clone()
        } else {
            String::new()
        };
        let ids = menu_ids(kind, &self.selection, asset.as_ref().map(|a| a.id.as_str()));
        let frame = asset
            .as_ref()
            .filter(|_| kind == "预览素材")
            .and_then(|a| self.player.frame(&a.id));
        self.popup = Some(Menu {
            ids: Arc::new(ids),
            frame,
            kind,
            asset,
            path,
            pos,
        });
        self.find.update(cx, |i, cx| {
            i.set_value(value, w, cx);
            i.focus(w, cx);
        });
        cx.notify();
    }
    pub fn destination(
        &mut self,
        kind: &'static str,
        ids: Arc<HashSet<String>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.menu(kind, None, String::new(), w.mouse_position(), w, cx);
        if let Some(menu) = &mut self.popup {
            menu.ids = ids
        }
    }
    pub fn submit_name(&mut self, cx: &Context<Self>) {
        if let Some(Menu {
            kind: "重命名",
            asset: Some(a),
            ..
        }) = &self.popup
        {
            self.send(Command::Relocate(
                a.id.clone(),
                Some(self.find.read(cx).value().to_string()),
                None,
            ));
            self.popup = None;
        }
    }
    fn execute(&mut self, m: Menu, action: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        self.popup = None;
        if m.kind == "连线" {
            if let Some(b) = &mut self.board.active {
                b.edges.retain(|e| !self.board.graph.edges.contains(&e.id));
                self.board.graph.edges.clear();
                self.save_board()
            }
            return;
        }
        if action == "框选标注" {
            self.board_marks();
            return;
        }
        if action == IMPORT_BOARD {
            self.import_fols(vec![]);
            return;
        }
        if action == EXPORT_BOARD {
            self.export_fol((m.kind == "画布管理").then_some(m.path));
            return;
        }
        if m.kind == "画布管理" {
            if self.board.active.as_ref().is_none_or(|b| b.id != m.path) {
                self.open_board(m.path.clone())
            }
            if self.board.active.as_ref().is_some_and(|b| b.id == m.path) {
                self.action(
                    if action == "重命名画布" {
                        "重命名"
                    } else {
                        "删除画布"
                    },
                    w,
                    cx,
                )
            }
            return;
        }
        if matches!(m.kind, "画布" | "画布项") {
            let op = match action {
                "添加素材" => "搜索",
                "新建便签" => "便签",
                "适应全部" => "适应",
                "重置 100%" | "重置视图" => "重置",
                "全局黑白灰度" | "全局黑白灰度  ✓" => "全灰",
                "重命名画布" => "重命名",
                "水平翻转" => "翻转",
                "黑白灰度" => "灰度",
                "从画布移除" => "移除",
                other => other,
            };
            if !matches!(op, "复制原图" | "复制文件" | "在资源管理器定位") {
                self.action(op, w, cx);
                return;
            }
        }
        let Menu {
            asset, path, pos, ..
        } = m;
        match action {
            "导入文件" | "导入到此文件夹" => self.choose(path, cx),
            "新建分类文件夹" | "新建文件夹" | "新建子文件夹" => {
                self.folder_dialog(&path, false, w, cx)
            }
            "修改图标与颜色" | "重命名" if m.kind == "文件夹" => {
                self.folder_dialog(&path, true, w, cx)
            }
            "新建同级文件夹" => {
                self.folder_dialog(path.rsplit_once('/').map_or("", |p| p.0), false, w, cx)
            }
            "对比图片…" | "对比视频…" | "加入画布" | "添加至文件夹" => {
                self.menu(action, asset, path, pos, w, cx);
                if let Some(sub) = &mut self.popup {
                    sub.ids = m.ids
                }
            }
            "AI 批量打标与摘要…" => self.open_analysis(&m.ids),
            "删除文件夹" => self.request_delete(HashSet::new(), Some(path)),
            "重命名" => self.menu(action, asset, path, pos, w, cx),

            "刷新素材库" => {
                self.boards();
                self.send(Command::Scan)
            }
            "预览" => {
                self.preview = true;
            }
            "打开设置" => self.settings_tab(0, w, cx),
            "打开当前目录" => {
                if let Err(e) = open::that_detached(self.library.root.join(path)) {
                    self.error(e)
                }
            }
            _ => {
                if let Some(a) = asset {
                    match action {
                        "设置当前画面为视频封面" | "拷贝当前画面" | "保存当前画面" => {
                            if let Some(frame) = m.frame {
                                self.frame_action(&a, frame, action)
                            }
                        }
                        "设为文件夹封面" => {
                            self.send(Command::FolderCover(a.folder_id.clone(), a.id.clone()))
                        }
                        "复制原图" | "复制文件" => {
                            self.copy_asset(&a, action == "复制原图")
                        }
                        "复制文件路径" => {
                            cx.write_to_clipboard(ClipboardItem::new_string(a.abs_path.clone()))
                        }
                        "在默认应用打开" => self.open_asset_default(&a.abs_path),
                        "在资源管理器定位" => cx.reveal_path(Path::new(&a.abs_path)),
                        "置顶" | "取消置顶" => {
                            self.send(Command::Pin(a.id.clone(), !a.pinned))
                        }
                        "删除到回收站" | "彻底删除" => {
                            self.request_delete((*m.ids).clone(), None)
                        }
                        "从画布移除" => self.action("移除", w, cx),
                        _ => {}
                    }
                }
            }
        }
    }
    pub fn context_menu(&mut self, m: &Menu, w: &Window, cx: &Context<Self>) -> Div {
        let size = w.viewport_size();
        let mut menu = stack()
            .absolute()
            .left(m.pos.x.min(size.width - px(270.)).max(px(0.)))
            .top(m.pos.y.min(size.height - px(100.)).max(px(0.)))
            .w(px(265.))
            .min_w_0()
            .overflow_hidden()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .p_2()
            .rounded_lg()
            .shadow_lg()
            .bg(rgb(0x23232a))
            .border_1()
            .border_color(rgba(0xffffff1a))
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(move |s, _: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                w.focus(&s.focus);
                s.popup = None;
                cx.notify();
            }))
            .child(Input::new(&self.find));
        if m.kind == "重命名" {
            return menu.child(button("rename", "确认重命名", cx, |s, _, cx| {
                s.submit_name(cx)
            }));
        }
        let q = self.find.read(cx).value().to_lowercase();
        let matches = |label: &str| menu_match(label, &q);
        let selected: Vec<_> = self
            .board
            .active
            .iter()
            .filter(|_| m.kind == "画布项")
            .flat_map(|b| &b.items)
            .filter(|i| self.board.selected.ids.contains(&i.id))
            .collect();
        let quick = board_quick(&selected, !self.board.graph.selected.is_empty());
        let show_quick = !quick.is_empty() && q.is_empty();
        if show_quick {
            let mut actions = bar().w_full();
            for &(name, active) in &quick {
                let label = if name == "聚焦选中项" {
                    "聚焦"
                } else {
                    name
                };
                let old = m.clone();
                actions = actions.child(
                    button(name, "", cx, move |s, w, cx| {
                        s.execute(old.clone(), name, w, cx)
                    })
                    .flex_1()
                    .justify_center()
                    .when(active, |d| d.bg(rgb(0x22445c)))
                    .child(icon(action_icon(name)).when(active, |d| d.text_color(rgb(0x7dd3fc))))
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(label).build(w, cx)
                    }),
                )
            }
            menu = menu.child(actions);
        }
        let base = if show_quick { 90. } else { 60. };
        let mut height: f32 = base;
        let max_rows = (f32::from(size.height) - base - 20.).max(32.);
        let mut rows = stack()
            .id("rows")
            .min_w_0()
            .overflow_hidden()
            .max_h(px(max_rows));
        if matches!(m.kind, "对比图片…" | "对比视频…")
            && let Some(a) = &m.asset
        {
            let peers: Vec<_> = self
                .library
                .assets
                .iter()
                .enumerate()
                .filter(|(n, b)| {
                    a.id != b.id && b.file_type == a.file_type && self.library.index[*n].matches(&q)
                })
                .map(|(_, b)| b.clone())
                .collect();
            let count = peers.len();
            let first_id = a.id.clone();
            if count > 0 {
                let h = (40. * count as f32).min(max_rows);
                return menu
                    .top(m.pos.y.min(size.height - px(h + 65.)).max(px(0.)))
                    .child(ui::overlay(
                        stack().h(px(h)),
                        &self.bars.peers,
                        uniform_list(
                            SharedString::from(format!("peers-{q}")),
                            count,
                            cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                                range
                                    .map(|n| {
                                        let b = &peers[n];
                                        let first = first_id.clone();
                                        let second = b.id.clone();
                                        let mut thumb = div()
                                            .w(px(42.))
                                            .h(px(30.))
                                            .rounded_md()
                                            .bg(rgb(0x17171a))
                                            .overflow_hidden();
                                        if let Some(media::Media::Picture(pic)) =
                                            s.decoder.get(b, false)
                                        {
                                            thumb = thumb.child(
                                                img(pic).size_full().object_fit(ObjectFit::Contain),
                                            )
                                        }
                                        button(("peer", n), "", cx, move |s, _, _| {
                                            s.popup = None;
                                            s.selection.select(first.clone(), false);
                                            s.selection.select(second.clone(), true);
                                            s.selection.current = Some(first.clone());
                                            s.player.first = Some(first.clone());
                                            s.player.compare = true;
                                        })
                                        .h(px(40.))
                                        .child(thumb)
                                        .child(div().min_w_0().truncate().child(b.name.clone()))
                                    })
                                    .collect::<Vec<_>>()
                            }),
                        )
                        .track_scroll(self.bars.peers.clone())
                        .size_full(),
                    ));
            }
            rows = rows.child(ui::heading("没有匹配的对比素材"));
            height += 36.;
        } else if matches!(m.kind, "添加至文件夹" | "收录位置" | "加入画布") {
            let boards = m.kind == "加入画布";
            let source = m.ids.clone();
            let options = if boards {
                self.board
                    .list
                    .iter()
                    .map(|b| (b.name.clone(), b.id.clone()))
                    .collect()
            } else {
                self.paths()
            };
            if boards && options.is_empty() {
                rows = rows.child("请先新建参考画布");
            }
            for (n, (name, id)) in options.into_iter().enumerate() {
                let label = if name.is_empty() {
                    "根目录".to_string()
                } else {
                    name
                };
                if !matches(&label) {
                    continue;
                }
                height += 30.;
                let a = source.clone();
                rows = rows.child(
                    button(("dest", n), label, cx, move |s, _, _| {
                        s.popup = None;
                        if a.is_empty() {
                            s.cg.folder = id.clone();
                        } else if boards {
                            let items: Vec<_> = s
                                .library
                                .assets
                                .iter()
                                .filter(|v| a.contains(&v.id))
                                .cloned()
                                .collect();
                            s.add_to_board(id.clone(), items);
                        } else {
                            let ids = s
                                .library
                                .assets
                                .iter()
                                .filter(|v| a.contains(&v.id) && v.folder_id != id)
                                .map(|v| v.id.clone())
                                .collect();
                            s.send(Command::Move(ids, id.clone()))
                        }
                    })
                    .truncate(),
                );
            }
        } else {
            let mut entries = match m.kind {
                "画布管理" => vec![IMPORT_BOARD, EXPORT_BOARD, "重命名画布", "删除画布"],
                "分类区" => vec!["新建分类文件夹"],
                "连线" => vec!["删除连线"],
                "文件夹" => vec![
                    "修改图标与颜色",
                    "重命名",
                    "新建子文件夹",
                    "新建同级文件夹",
                    "导入到此文件夹",
                    "打开当前目录",
                    "删除文件夹",
                ],
                _ => vec![
                    "导入文件",
                    "新建文件夹",
                    "刷新素材库",
                    "打开当前目录",
                    "打开设置",
                ],
            };
            if let Some(a) = &m.asset {
                entries = vec![
                    "预览",
                    "在默认应用打开",
                    "在资源管理器定位",
                    "添加至文件夹",
                    if a.pinned { "取消置顶" } else { "置顶" },
                    "加入画布",
                    "重命名",
                ];
                match a.file_type.as_str() {
                    "image" => entries.insert(1, "对比图片…"),
                    "video" => entries.insert(1, "对比视频…"),
                    _ => (),
                }
                if m.kind == "预览素材" {
                    entries.remove(0);
                }
                if !a.folder_id.is_empty() {
                    entries.push("设为文件夹封面")
                }
                if m.frame.is_some() {
                    entries.splice(
                        0..0,
                        ["设置当前画面为视频封面", "拷贝当前画面", "保存当前画面"],
                    );
                }
                if a.file_type == "image" {
                    if self.board.active.is_none() {
                        entries.push("AI 批量打标与摘要…")
                    }
                    entries.push("复制原图")
                }
                entries.extend([
                    "复制文件",
                    "复制文件路径",
                    if self.board.active.is_some() {
                        "从画布移除"
                    } else {
                        if self.modes.1 == LocalDeleteMode::Permanent {
                            "彻底删除"
                        } else {
                            "删除到回收站"
                        }
                    },
                ]);
            }
            let board_menu = matches!(m.kind, "画布" | "画布项" | "画布管理");
            if board_menu {
                entries = board_entries(
                    m.kind,
                    &selected,
                    m.asset.is_some(),
                    self.board.current(),
                    self.board.drawing_active(),
                    self.board
                        .active
                        .as_ref()
                        .is_some_and(|b| b.global_grayscale),
                );
            }
            if m.kind == "画布项" {
                if selected.iter().any(|i| i.kind == "note")
                    && (self.board.grouped()
                        || selected
                            .iter()
                            .any(|i| matches!(i.kind.as_str(), "image" | "video")))
                {
                    insert_sheet(&mut entries);
                }
                if self.board.graph.selected.is_empty()
                    && self.board.active.as_ref().is_some_and(|b| {
                        b.items
                            .iter()
                            .filter(|i| {
                                i.kind == "image" && self.board.selected.ids.contains(&i.id)
                            })
                            .count()
                            == self.board.selected.ids.len()
                    })
                {
                    if matches!(self.board.selected.ids.len(), 1 | 2) {
                        let pos = entries
                            .iter()
                            .position(|&e| e == "复制文件")
                            .or_else(|| entries.iter().position(|&e| e == "复制原图"))
                            .map(|p| p + 1)
                            .unwrap_or(entries.len());
                        entries.insert(pos, "对比画面");
                    }
                }
                if !q.is_empty() {
                    entries.extend(quick.iter().map(|&(name, _)| name));
                }
            }
            let mut previous = "";
            let mut any = false;
            for (n, label) in entries.into_iter().enumerate().filter(|(_, l)| matches(l)) {
                let danger = is_danger(label);
                let (group, symbol) = if board_menu {
                    board_symbol(label)
                } else {
                    ("", action_icon(label))
                };
                let group = if m.kind == "画布" && symbol == "brush" {
                    "创建与标注"
                } else {
                    group
                };
                if group != previous {
                    height += 25.;
                    rows = rows.child(
                        div()
                            .h(px(25.))
                            .flex_shrink_0()
                            .when(any, |d| d.border_t_1().border_color(rgba(0xffffff18)))
                            .pt_1()
                            .px_2()
                            .text_xs()
                            .text_color(rgb(0x8e93a6))
                            .child(group),
                    );
                    previous = group;
                }
                if any
                    && !board_menu
                    && (danger
                        || matches!(
                            label,
                            "在默认应用打开"
                                | "适应全部"
                                | "重命名画布"
                                | "添加至文件夹"
                                | "复制原图"
                                | "刷新素材库"
                        ))
                {
                    height += 9.;
                    rows = rows.child(
                        div()
                            .flex_shrink_0()
                            .my(px(4.))
                            .h(px(1.))
                            .bg(rgba(0xffffff14)),
                    );
                }
                any = true;
                height += 32.;
                let shortcut = self.keys.hint(match label {
                    "预览" => "preview",
                    "重命名" if m.asset.is_some() => "rename",
                    "复制文件路径" => "path",
                    "复制原图" => "copy",
                    "从画布移除" | "删除到回收站" | "彻底删除" => "delete",
                    "添加素材" => "focus",
                    "新建便签" => "note",
                    "水平翻转" => "flip",
                    "黑白灰度" => "gray",
                    "裁切" => "crop",
                    "紧密排布" => "pack",
                    "刷新素材库" => "refresh",
                    "撤销" => "undo",
                    "重做" => "redo",
                    _ => "",
                });
                let menu = m.clone();
                rows = rows.child(
                    button(("entry", n), "", cx, move |s, w, cx| {
                        s.execute(menu.clone(), label, w, cx)
                    })
                    .h(px(32.))
                    .gap_2()
                    .child(
                        icon(symbol)
                            .when(board_menu, |i| {
                                i.text_color(rgb(match symbol {
                                    "import" => 0x6ee7b7,
                                    "palette" | "depth" | "collage" | "copy" | "copy-image"
                                    | "compare" | "slides" | "export" => 0x7dd3fc,
                                    "brush" | "note" => 0xc4b5fd,
                                    _ => 0xb3bfce,
                                }))
                            })
                            .when(danger, |i| i.text_color(rgb(0xfb7185))),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(div().text_xs().text_color(rgb(0x9ca3b4)).child(shortcut))
                    .when(danger, |b| {
                        b.text_color(rgb(0xfb7185))
                            .hover(|h| h.bg(rgba(0xfb71851a)).text_color(rgb(0xfda4af)))
                    }),
                );
            }
        }
        if height == base {
            rows = rows.child(div().p_2().child(ui::heading("无匹配操作")));
            height += 36.
        }
        menu.top(
            m.pos
                .y
                .min(size.height - px(height.min(max_rows + base) + 6.))
                .max(px(0.)),
        )
        .child(ui::vertical(
            stack().max_h(px(max_rows)),
            &self.bars.menu,
            rows,
        ))
    }
    pub fn filter_bar(&self, cx: &Context<Self>) -> Div {
        let mut d = bar()
            .flex_wrap()
            .px_3()
            .py_1()
            .bg(rgb(0x222229))
            .when(self.filters.open, |bar| {
                bar.child(button("dedup", "查重清理", cx, |s, _, _| {
                    s.scan_duplicates(2)
                }))
            })
            .when_some(self.filters.color, |bar, f| {
                bar.child(
                    button("clear-color", "", cx, |s, _, _| {
                        s.filters.color = None;
                        s.scroll = Default::default();
                        s.refresh()
                    })
                    .rounded_full()
                    .bg(rgb(0x353843))
                    .child(div().size(px(13.)).rounded_full().bg(rgb(f.rgb)))
                    .child(format!("#{:06X}  ×", f.rgb)),
                )
            });
        if !self.filters.open {
            return d;
        }
        d = d.child(ui::heading("格式"));
        let mut formats = std::collections::BTreeSet::new();
        let mut tags = HashMap::new();
        for a in &self.library.assets {
            formats.insert(&a.format);
            for t in &a.tags {
                *tags.entry(t).or_insert(0usize) += 1
            }
        }
        for (i, f) in formats.into_iter().enumerate() {
            let name = f.clone();
            d = d.child(
                button(("fmt", i), f.clone(), cx, move |s, _, _| {
                    toggle_value(&mut s.filters.format, &name);
                    s.refresh()
                })
                .when(self.filters.format == *f, |b| b.text_color(rgb(0x38bdf8))),
            );
        }
        d = d.child(ui::heading("评分").ml_3());
        for i in 1usize..=5 {
            d = d.child(
                bar()
                    .id(("stars", i))
                    .h(px(30.))
                    .px_2()
                    .gap_1p5()
                    .cursor_pointer()
                    .flex_shrink_0()
                    .on_click(cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        w.focus(&s.focus);
                        toggle_value(&mut s.filters.stars, &(i as u8));
                        s.refresh();
                        cx.notify();
                    }))
                    .group("rating-filter")
                    .hover(|b| b.text_color(rgb(0xfbbf24)))
                    .child(if self.filters.stars == i as u8 {
                        icon("star-fill").text_color(rgb(0xfbbf24))
                    } else {
                        icon("star")
                            .text_color(rgb(0x868691))
                            .group_hover("rating-filter", |b| b.text_color(rgb(0xfbbf24)))
                    })
                    .child(format!("{i}+"))
                    .when(self.filters.stars == i as u8, |b| {
                        b.text_color(rgb(0xfbbf24))
                    }),
            );
        }
        if !tags.is_empty() {
            d = d.child(ui::heading("标签").ml_3());
        }
        let mut tags: Vec<_> = tags.into_iter().collect();
        tags.sort_by_key(|(t, n)| (std::cmp::Reverse(*n), *t));
        for (i, (t, _)) in tags.into_iter().take(8).enumerate() {
            let (_, color) = self.tag_color(t);
            let name = t.clone();
            d = d.child(
                button(("tagfilter", i), format!("#{t}"), cx, move |s, _, _| {
                    toggle_value(&mut s.filters.tag, &name);
                    s.refresh()
                })
                .rounded_full()
                .text_color(rgb(color))
                .bg(rgba(color << 8 | 0x18))
                .border_1()
                .border_color(rgba(color << 8 | 0x55))
                .when(self.filters.tag == *t, |b| {
                    b.border_color(rgb(color)).bg(rgba(color << 8 | 0x44))
                }),
            );
        }
        d.child(button("reset", "重置", cx, |s, _, _| {
            s.filters = Filters {
                open: true,
                ..Default::default()
            };
            s.refresh()
        }))
    }
    pub fn settings_panel(&self, tab: usize, cx: &Context<Self>) -> Div {
        let mut tabs = bar().bg(rgb(0x15151a)).p_1().rounded_lg().flex_shrink_0();
        for (i, title) in [
            "常规",
            "快捷键",
            "谷歌硬盘",
            "浏览器剪藏",
            "更新",
            "API 与 Agent",
        ]
        .into_iter()
        .enumerate()
        {
            tabs = tabs.child(
                button(("tab", i), title, cx, move |s, w, cx| {
                    s.settings_tab(i, w, cx)
                })
                .flex_1()
                .justify_center()
                .when(i == tab, |b| b.bg(rgb(0x343641)).text_color(rgb(0x7dd3fc))),
            );
        }
        let page = match tab {
            1 => self.shortcuts_panel(cx),
            2 => self.google(cx),
            3 => self.clipper(cx),
            4 => self.update_view(cx),
            5 => self.ai_panel(cx),
            _ => {
                let mut recent = ui::inset().child(ui::heading("最近使用的资产库"));
                if let Ok(cfg) = backend::config()
                    && let Some(list) = cfg["recent_vaults"].as_array()
                {
                    for (i, path) in list.iter().filter_map(|p| p.as_str()).enumerate() {
                        let label = path.to_owned();
                        let path = label.clone();
                        recent = recent.child(
                            button(("recent", i), "", cx, move |s, _, _| {
                                s.send(Command::Switch(path.clone().into()))
                            })
                            .w_full()
                            .min_w_0()
                            .child(icon("folder"))
                            .h_auto()
                            .min_h(px(30.))
                            .py_1()
                            .child(div().min_w_0().flex_1().whitespace_normal().child(label)),
                        );
                    }
                }
                stack()
                    .gap_3()
                    .flex_shrink_0()
                    .when(cfg!(windows), |d| {
                        d.child(
                            ui::inset()
                                .child(ui::heading("视频解码器"))
                                .child(video::codecs::control(0, cx)),
                        )
                    })
                    .child(
                        ui::inset()
                            .child(ui::heading("当前资产库"))
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_sm()
                                    .child(self.library.root.display().to_string()),
                            )
                            .child(
                                bar()
                                    .child(ui::primary(button(
                                        "change",
                                        "切换资产库",
                                        cx,
                                        |s, _, _| {
                                            s.background(
                                                || Ok(rfd::FileDialog::new().pick_folder()),
                                                |s, p, _| {
                                                    if let Some(p) = p {
                                                        s.send(Command::Switch(p))
                                                    }
                                                },
                                            )
                                        },
                                    )))
                                    .child(
                                        button("reveal", "打开目录", cx, |s, _, _| {
                                            if let Err(e) = open::that_detached(&s.library.root) {
                                                s.error(e)
                                            }
                                        })
                                        .bg(rgb(0x23232a))
                                        .border_1()
                                        .border_color(rgba(0xffffff1a)),
                                    ),
                            ),
                    )
                    .child(self.storage(cx))
                    .child(
                        ui::inset()
                            .child(ui::heading("文件管理"))
                            .child(ui::toggle(
                                "mode",
                                "复制入库",
                                "关闭后，同一磁盘上的文件将移动到资产库",
                                self.modes.0 == ImportMode::Copy,
                                cx,
                                |s, _, _| {
                                    s.send(Command::Settings(Modes(
                                        if s.modes.0 == ImportMode::Copy {
                                            ImportMode::Move
                                        } else {
                                            ImportMode::Copy
                                        },
                                        s.modes.1,
                                    )))
                                },
                            ))
                            .child(ui::toggle(
                                "trash",
                                "删除时移至回收站",
                                "关闭后将永久删除本地文件",
                                self.modes.1 == LocalDeleteMode::Trash,
                                cx,
                                |s, _, _| {
                                    s.send(Command::Settings(Modes(
                                        s.modes.0,
                                        if s.modes.1 == LocalDeleteMode::Trash {
                                            LocalDeleteMode::Permanent
                                        } else {
                                            LocalDeleteMode::Trash
                                        },
                                    )))
                                },
                            )),
                    )
                    .child(recent)
            }
        };
        let card = stack()
            .w(px(660.))
            .h_full()
            .max_h(px(640.))
            .p_5()
            .gap_3()
            .bg(rgb(0x1e1e24))
            .rounded_xl()
            .border_1()
            .border_color(rgba(0xffffff1a))
            .shadow_2xl()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                bar()
                    .gap_2()
                    .child(icon("settings"))
                    .child(div().text_lg().flex_1().child("设置"))
                    .child(
                        button("done", "", cx, |s, _, _| s.settings = None).child(icon("close")),
                    ),
            )
            .child(tabs)
            .child(ui::vertical(
                ui::fill(),
                &self.bars.settings,
                stack()
                    .id(("settings", tab))
                    .flex_1()
                    .min_h_0()
                    .child(page.w_full().min_w_0().flex_shrink_0()),
            ));
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000099))
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| {
                    s.settings = None;
                    w.focus(&s.focus);
                    cx.stop_propagation();
                    cx.notify()
                }),
            )
            .child(card)
    }
}

#[core::prelude::v1::test]
fn batch_menu_and_comparison_scope() {
    let mut selection = Selection::default();
    selection.select("one".into(), false);
    selection.select("two".into(), true);
    selection.context("one".into());
    assert_eq!(menu_ids("素材", &selection, Some("one")), selection.ids);
    assert_eq!(
        menu_ids("预览素材", &selection, Some("two")),
        HashSet::from(["two".into()])
    );
    selection.context("three".into());
    assert_eq!(selection.ids, HashSet::from(["three".into()]));
}
#[core::prelude::v1::test]
fn filter_threshold_and_toggle() {
    let tmp = tempfile::tempdir().unwrap();
    let db = VaultDb::open(&tmp.path().join(".test.db")).unwrap();
    std::fs::write(tmp.path().join("example.txt"), "text").unwrap();
    folio_core::scanner::scan_import(tmp.path(), &db, &HashSet::from(["example.txt".into()]))
        .unwrap();
    let mut a = db.list_assets().unwrap().pop().unwrap();
    a.rating = 7;
    a.tags = vec!["标签".into()];
    let mut filters = Filters::default();
    toggle_value(&mut filters.stars, &3);
    toggle_value(&mut filters.tag, &a.tags[0]);
    toggle_value(&mut filters.format, &a.format);
    assert!(filters.active() && filters.accepts(&a));
    filters.stars = 4;
    assert!(!filters.accepts(&a));
    filters.stars = 3;
    a.rating = 6;
    assert!(filters.accepts(&a));
    a.rating = 5;
    assert!(!filters.accepts(&a));
    toggle_value(&mut filters.stars, &3);
    toggle_value(&mut filters.tag, &a.tags[0]);
    toggle_value(&mut filters.format, &a.format);
    assert!(!filters.active() && filters.accepts(&a));
}

fn board_quick(
    selected: &[&folio_core::models::BoardItem],
    has_nodes: bool,
) -> Vec<(&'static str, bool)> {
    if selected.is_empty() {
        return vec![];
    }
    let mut actions = vec![("聚焦选中项", false)];
    let single =
        !has_nodes && selected.len() == 1 && matches!(selected[0].kind.as_str(), "image" | "video");
    if single {
        let cropped = selected[0].crop_json.is_some();
        actions.push((if cropped { "还原裁切" } else { "裁切" }, cropped));
    }
    let targets: Vec<_> = selected
        .iter()
        .filter(|i| single || i.kind == "image")
        .collect();
    if !targets.is_empty() {
        actions.extend([
            ("水平翻转", targets.iter().all(|i| i.flip_x)),
            ("垂直翻转", targets.iter().all(|i| i.flip_y)),
            ("黑白灰度", targets.iter().all(|i| i.grayscale)),
        ]);
    }
    actions
}
fn board_entries(
    kind: &str,
    selected: &[&folio_core::models::BoardItem],
    asset: bool,
    _current: Option<&folio_core::models::BoardItem>,
    drawing: bool,
    gray: bool,
) -> Vec<&'static str> {
    let brush = if drawing {
        "退出画笔 (Esc)"
    } else {
        "画笔标注 (B)"
    };
    if kind == "画布管理" {
        return vec![IMPORT_BOARD, EXPORT_BOARD, "重命名画布", "删除画布"];
    }
    if kind == "画布" {
        return vec![
            "添加素材",
            "新建便签",
            "添加 AI 生图节点",
            brush,
            "适应全部",
            "重置视图",
            "紧密排布",
            if gray {
                "全局黑白灰度  ✓"
            } else {
                "全局黑白灰度"
            },
            "导出画布全景图 PNG…",
            IMPORT_BOARD,
            EXPORT_BOARD,
        ];
    }
    let mut entries = vec![];
    let image = !selected.is_empty() && selected.iter().all(|i| i.kind == "image");
    if selected.iter().any(|i| board::external::external(i)) {
        entries.push("导入到素材库");
    }
    if selected.len() >= 2 {
        entries.push("导出拼图 PNG…")
    }
    if image {
        entries.push("复制原图")
    }
    if asset {
        entries.push("复制文件")
    }
    if image {
        entries.push("作为参考图发到 AI 生图节点")
    }
    if selected.iter().any(|i| board::agent::attachable(&i.kind)) {
        entries.push("发给右侧 Agent")
    }
    if let [i] = selected {
        match i.kind.as_str() {
            "image" => entries.extend(["框选标注", "调色盘…", "深度贴图…"]),
            "video" => entries.extend(["调色盘…", "深度贴图…"]),
            "note" => entries.push("编辑便签"),
            _ => (),
        }
    }
    if selected.len() == 1 && asset {
        entries.push("在资源管理器定位")
    }
    entries.push("新建便签");
    entries.push("从画布移除");
    entries
}
pub(crate) const SHEET: &str = "导出故事板…";
fn insert_sheet(entries: &mut Vec<&'static str>) {
    let pos = entries
        .iter()
        .position(|e| *e == "导出拼图 PNG…")
        .map_or(0, |i| i + 1);
    entries.insert(pos, SHEET);
}
fn menu_match(label: &str, q: &str) -> bool {
    Index::new(label, if label == SHEET { "png 长图 pdf" } else { "" }, &[]).matches(q)
}
#[core::prelude::v1::test]
fn single_story_export() {
    let mut entries = vec!["导出拼图 PNG…", "打组"];
    insert_sheet(&mut entries);
    assert_eq!(entries, ["导出拼图 PNG…", "导出故事板…", "打组"]);
    for q in ["故事板", "png", "pdf", "长图"] {
        assert!(menu_match(SHEET, q));
    }
    assert_eq!(board_symbol(SHEET), ("导出与入库", "slides"));
}

fn is_danger(label: &str) -> bool {
    label.starts_with("删除") || matches!(label, "彻底删除" | "确认移至回收站" | "从画布移除")
}

pub(crate) fn action_icon(label: &str) -> &'static str {
    if is_danger(label) {
        return "delete";
    }
    match label {
        "预览" => "preview",
        "对比图片…" | "对比视频…" | "对比画面" | "双屏对比" => "compare",
        "在默认应用打开" => "open",
        "在资源管理器定位" => "locate",
        "添加至文件夹" => "folder",
        "新建文件夹" | "新建子文件夹" | "新建同级文件夹" | "新建分类文件夹" => {
            "folder-add"
        }
        "打开当前目录" => "folder-open",
        "置顶" | "取消置顶" => "pin",
        "加入画布" | "放到画布" => "board",
        "重命名" | "重命名画布" => "nib",
        "修改图标与颜色" | "调色盘…" => "palette",
        "设为文件夹封面" | "设置当前画面为视频封面" => "cover",
        "AI 批量打标与摘要…" => "ai-tag",
        "添加 AI 生图节点" | "作为参考图发到 AI 生图节点" => "nodes",
        "发给右侧 Agent" => "agent",
        "复制原图" | "拷贝当前画面" => "copy-image",
        "复制文件" => "copy",
        "复制文件路径" | "复制链接" => "link",
        EXPORT_BOARD | "保存当前画面" | "导出画布全景图 PNG…" => "export",
        "导出拼图 PNG…" => "collage",
        SHEET => "slides",
        IMPORT_BOARD | "导入文件" | "导入到此文件夹" | "导入到素材库" => "import",
        "刷新素材库" => "refresh",
        "打开设置" => "settings",
        "添加素材" => "add",
        "新建便签" | "编辑便签" => "note",
        "画笔标注 (B)" | "退出画笔 (Esc)" => "brush",
        "深度贴图…" => "depth",
        "裁切" | "还原裁切" => "crop",
        "框选标注" => "annotate",
        "水平翻转" => "flip",
        "垂直翻转" => "flip-v",
        "黑白灰度" | "全局黑白灰度" | "全局黑白灰度  ✓" => "grayscale",
        "打组" | "取消打组" => "group",
        "紧密排布" | "选区紧密排布" => "compact",
        "横向排成一行" => "arrange-row",
        "竖向排成一列" => "arrange-col",
        "左对齐" => "align-left",
        "水平居中" => "align-center-h",
        "右对齐" => "align-right",
        "顶对齐" => "align-top",
        "垂直居中" => "align-center-v",
        "底对齐" => "align-bottom",
        "适应全部" => "fit",
        "重置 100%" | "重置视图" => "reset",
        "聚焦选中项" => "focus-item",
        "撤销" => "nav-back",
        "重做" => "nav-forward",
        _ => "doc",
    }
}

pub(crate) fn board_symbol(label: &str) -> (&'static str, &'static str) {
    let group = match label {
        "导入到素材库"
        | SHEET
        | "导出画布全景图 PNG…"
        | "导出拼图 PNG…"
        | "复制原图"
        | "复制文件"
        | "对比画面" => "导出与入库",
        "框选标注" | "调色盘…" | "深度贴图…" | "裁切" | "还原裁切" | "水平翻转" | "垂直翻转"
        | "黑白灰度" | "编辑便签" | "画笔标注 (B)" | "退出画笔 (Esc)" => {
            "调色与编辑"
        }
        "打组" | "取消打组" => "分组",
        "选区紧密排布" | "横向排成一行" | "竖向排成一列" | "左对齐" | "水平居中" | "右对齐"
        | "顶对齐" | "垂直居中" | "底对齐" => "排列与对齐",
        "在资源管理器定位" => "图层与定位",
        "从画布移除" => "移除",
        "添加素材" | "新建便签" => "创建与标注",
        "添加 AI 生图节点" | "作为参考图发到 AI 生图节点" | "发给右侧 Agent" => {
            "节点"
        }
        "适应全部"
        | "重置 100%"
        | "重置视图"
        | "聚焦选中项"
        | "紧密排布"
        | "全局黑白灰度"
        | "全局黑白灰度  ✓" => "视图与排布",
        IMPORT_BOARD | EXPORT_BOARD | "重命名画布" | "删除画布" => "画布管理",
        _ => "",
    };
    (group, action_icon(label))
}

#[core::prelude::v1::test]
fn menu_icons_cover_all_actions_and_aliases() {
    let cases: &[(&str, &[&str])] = &[
        ("preview", &["预览"]),
        (
            "compare",
            &["对比图片…", "对比视频…", "对比画面", "双屏对比"],
        ),
        ("open", &["在默认应用打开"]),
        ("locate", &["在资源管理器定位"]),
        ("folder", &["添加至文件夹"]),
        (
            "folder-add",
            &[
                "新建文件夹",
                "新建子文件夹",
                "新建同级文件夹",
                "新建分类文件夹",
            ],
        ),
        ("folder-open", &["打开当前目录"]),
        ("pin", &["置顶", "取消置顶"]),
        ("board", &["加入画布", "放到画布"]),
        ("nib", &["重命名", "重命名画布"]),
        ("palette", &["修改图标与颜色", "调色盘…"]),
        ("cover", &["设为文件夹封面", "设置当前画面为视频封面"]),
        ("ai-tag", &["AI 批量打标与摘要…"]),
        ("nodes", &["添加 AI 生图节点", "作为参考图发到 AI 生图节点"]),
        ("agent", &["发给右侧 Agent"]),
        ("copy-image", &["复制原图", "拷贝当前画面"]),
        ("copy", &["复制文件"]),
        ("link", &["复制文件路径", "复制链接"]),
        (
            "export",
            &[EXPORT_BOARD, "保存当前画面", "导出画布全景图 PNG…"],
        ),
        ("collage", &["导出拼图 PNG…"]),
        ("slides", &["导出故事板…"]),
        (
            "import",
            &[IMPORT_BOARD, "导入文件", "导入到此文件夹", "导入到素材库"],
        ),
        ("refresh", &["刷新素材库"]),
        ("settings", &["打开设置"]),
        ("add", &["添加素材"]),
        ("note", &["新建便签", "编辑便签"]),
        ("brush", &["画笔标注 (B)", "退出画笔 (Esc)"]),
        ("depth", &["深度贴图…"]),
        ("crop", &["裁切", "还原裁切"]),
        ("annotate", &["框选标注"]),
        ("flip", &["水平翻转"]),
        ("flip-v", &["垂直翻转"]),
        (
            "grayscale",
            &["黑白灰度", "全局黑白灰度", "全局黑白灰度  ✓"],
        ),
        ("group", &["打组", "取消打组"]),
        ("compact", &["紧密排布", "选区紧密排布"]),
        ("arrange-row", &["横向排成一行"]),
        ("arrange-col", &["竖向排成一列"]),
        ("align-left", &["左对齐"]),
        ("align-center-h", &["水平居中"]),
        ("align-right", &["右对齐"]),
        ("align-top", &["顶对齐"]),
        ("align-center-v", &["垂直居中"]),
        ("align-bottom", &["底对齐"]),
        ("fit", &["适应全部"]),
        ("reset", &["重置 100%", "重置视图"]),
        ("focus-item", &["聚焦选中项"]),
        ("nav-back", &["撤销"]),
        ("nav-forward", &["重做"]),
        (
            "delete",
            &[
                "删除画布",
                "删除连线",
                "删除文件夹",
                "删除到回收站",
                "彻底删除",
                "确认移至回收站",
                "从画布移除",
            ],
        ),
    ];
    for &(expected, labels) in cases {
        for &label in labels {
            let key = action_icon(label);
            assert_ne!(key, "doc", "{label}");
            assert_eq!(key, expected, "{label}");
            assert_eq!(is_danger(label), expected == "delete", "{label}");
        }
    }
    assert_eq!(board_symbol(SHEET).1, "slides");
    assert_eq!(board_symbol("复制原图").1, "copy-image");
    assert_eq!(board_symbol("对比画面").1, "compare");
}

#[core::prelude::v1::test]
fn asset_menu_icons_are_distinct() {
    for delete in ["删除到回收站", "彻底删除"] {
        let mut seen = std::collections::HashSet::new();
        for label in [
            "预览",
            "对比图片…",
            "加入画布",
            "重命名",
            "AI 批量打标与摘要…",
            "复制原图",
            "复制文件",
            "复制文件路径",
            delete,
        ] {
            assert!(seen.insert(action_icon(label)), "{label}");
        }
    }
}

#[core::prelude::v1::test]
fn board_menu_groups() {
    let mut photo:folio_core::models::BoardItem=serde_json::from_value(serde_json::json!({
"id":"photo","kind":"image","x":0,"y":0,"width":40,"height":20,"z_index":1,"flip_x":false,"grayscale":false,"note_text":""
})).unwrap();
    let external = photo.clone();
    photo.asset_id = Some("library".into());
    for item in [&external, &photo] {
        let labels = board_entries(
            "画布项",
            &[&photo, &external],
            true,
            Some(item),
            false,
            false,
        );
        assert!(labels.contains(&"导入到素材库"));
        assert!(!labels.contains(&"画笔标注 (B)"));
        assert_eq!(
            &labels[..4],
            ["导入到素材库", "导出拼图 PNG…", "复制原图", "复制文件"]
        );
        assert!(!labels.contains(&"适应全部") && !labels.contains(&"重置视图"));
        assert!(!labels.contains(&"排列与对齐 ▸"));
        assert!(!labels.contains(&"左对齐"));
        assert!(!labels.contains(&"打组") && !labels.contains(&"取消打组"));
    }
    let single = board_entries("画布项", &[&photo], true, Some(&photo), true, false);
    assert!(single.contains(&"新建便签"));
    assert_eq!(&single[..2], ["复制原图", "复制文件"]);
    assert!(!single.contains(&"导出拼图 PNG…"));
    let quick = board_quick(&[&photo], false);
    assert_eq!(
        quick,
        vec![
            ("聚焦选中项", false),
            ("裁切", false),
            ("水平翻转", false),
            ("垂直翻转", false),
            ("黑白灰度", false)
        ]
    );
    assert!(quick.iter().all(|(name, _)| !single.contains(name)));
    let mut video = photo.clone();
    video.kind = "video".into();
    video.flip_y = true;
    video.crop_json = Some("{}".into());
    for kind in ["note", "doc"] {
        let mut doc = photo.clone();
        doc.kind = kind.into();
        let menu = board_entries("画布项", &[&video, &doc, &photo], false, None, false, false);
        assert!(menu.contains(&"发给右侧 Agent"));
        assert!(!menu.contains(&"作为参考图发到 AI 生图节点"));
    }
    let menu = board_entries("画布项", &[&video], false, None, false, false);
    assert!(menu.contains(&"发给右侧 Agent"));
    assert!(!menu.contains(&"作为参考图发到 AI 生图节点"));
    let video_actions = board_quick(&[&video], false);
    assert!(video_actions.contains(&("还原裁切", true)));
    assert!(video_actions.contains(&("垂直翻转", true)));
    assert_eq!(board_quick(&[&photo, &video], false).len(), 4);
    assert!(!single.contains(&"适应全部") && !single.contains(&"重置视图"));
    assert!(!single.contains(&"选区紧密排布"));
    assert!(!single.contains(&"退出画笔 (Esc)"));
    let blank = board_entries("画布", &[], false, None, false, false);
    assert!(blank.contains(&"导出画布全景图 PNG…"));
    assert!(blank.contains(&"画笔标注 (B)"));
    assert!(!blank.contains(&"重命名画布") && !blank.contains(&"删除画布"));
    assert!(blank.contains(&"适应全部") && blank.contains(&"重置视图"));
    assert!(!blank.contains(&"添加 Agent 节点"));
    assert!(blank.contains(&"添加 AI 生图节点"));
    assert!(single.contains(&"发给右侧 Agent"));
    for label in blank
        .into_iter()
        .chain(single)
        .chain(quick.into_iter().map(|(name, _)| name))
        .chain(board::layout::ACTIONS)
        .chain([
            "导出拼图 PNG…",
            "调色盘…",
            "深度贴图…",
            "导入到素材库",
            "画笔标注 (B)",
            "对比画面",
        ])
    {
        let (group, key) = board_symbol(label);
        assert!(!group.is_empty());
        assert_ne!(key, "doc", "{label}");
        assert!(
            AssetSource::load(&crate::icons::Icons, key)
                .unwrap()
                .is_some()
        );
    }
}
