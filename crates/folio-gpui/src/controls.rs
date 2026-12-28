use super::*;
use folio_core::models::FolderNode;
use search::Index;
use std::path::Path;
#[derive(Clone)]
pub struct Menu {
    pub kind: &'static str,
    asset: Option<Arc<Asset>>,
    path: String,
    pos: Point<Pixels>,
}
#[derive(Default)]
pub struct Filters {
    pub open: bool,
    pub format: String,
    pub stars: u8,
    pub tag: String,
}
impl Filters {
    pub fn accepts(&self, a: &Asset) -> bool {
        (self.format.is_empty() || a.format == self.format)
            && (self.stars == 0 || a.rating == self.stars)
            && (self.tag.is_empty() || a.tags.contains(&self.tag))
    }
}
fn copy(path: String, image: bool) -> anyhow::Result<()> {
    // Keep the X11 selection owner alive even after the decoding thread exits.
    static CLIP: std::sync::OnceLock<std::sync::Mutex<arboard::Clipboard>> =
        std::sync::OnceLock::new();
    let pixels = if image {
        Some(
            image::ImageReader::open(&path)?
                .with_guessed_format()?
                .decode()?
                .into_rgba8(),
        )
    } else {
        None
    };
    if CLIP.get().is_none() {
        let _ = CLIP.set(std::sync::Mutex::new(arboard::Clipboard::new()?));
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
        })?
    } else {
        cb.set().file_list(&[path])?
    }
    Ok(())
}
impl Studio {
    pub fn copy_asset(&self, a: &Asset, original: bool) {
        let image = original && a.file_type == "image";
        let path = a.abs_path.clone();
        self.background(
            move || copy(path, image).map_err(|e| e.to_string()),
            move |s, _, _| {
                s.toast = Some((
                    if image {
                        "已复制原图"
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
        let value = if kind == "重命名" {
            asset.as_ref().unwrap().name.clone()
        } else {
            String::new()
        };
        self.popup = Some(Menu {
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
        let Menu {
            asset, path, pos, ..
        } = m;
        match action {
            "导入文件" | "导入到此文件夹" => self.choose(path, cx),
            "新建文件夹" | "新建子文件夹" => self.send(Command::Folder(path)),
            "新建同级文件夹" => self.send(Command::Folder(
                Path::new(&path)
                    .parent()
                    .unwrap_or(Path::new(""))
                    .to_string_lossy()
                    .into(),
            )),
            "删除文件夹" | "重命名" | "添加至文件夹" | "加入画布" => {
                self.menu(action, asset, path, pos, w, cx)
            }
            "确认移至回收站" => self.send(Command::RemoveFolder(path)),
            "刷新素材库" => {
                self.boards();
                self.send(Command::Scan)
            }
            "打开设置" => self.settings = Some(0),
            "打开当前目录" => {
                if let Err(e) = open::that_detached(self.library.root.join(path)) {
                    self.error(e)
                }
            }
            _ => {
                if let Some(a) = asset {
                    match action {
                        "复制原图" | "复制文件" => {
                            self.copy_asset(&a, action == "复制原图")
                        }
                        "复制文件路径" => {
                            cx.write_to_clipboard(ClipboardItem::new_string(a.abs_path.clone()))
                        }
                        "在默认应用打开" => {
                            if let Err(e) = open::that_detached(&a.abs_path) {
                                self.error(e)
                            }
                        }
                        "在资源管理器定位" => cx.reveal_path(Path::new(&a.abs_path)),
                        "置顶" | "取消置顶" => {
                            self.send(Command::Pin(a.id.clone(), !a.pinned))
                        }
                        "删除到回收站" => self.send(Command::Delete(
                            HashSet::from([a.id.clone()]),
                            LocalDeleteMode::Trash,
                        )),
                        "从画布移除" => self.action("移除", w, cx),
                        _ => {}
                    }
                }
            }
        }
    }
    pub fn context_menu(&self, m: &Menu, w: &Window, cx: &Context<Self>) -> Div {
        let size = w.viewport_size();
        let mut menu = stack()
            .absolute()
            .left(m.pos.x.min(size.width - px(270.)))
            .top(m.pos.y.min(size.height - px(450.)).max(px(0.)))
            .w(px(265.))
            .p_2()
            .rounded_lg()
            .shadow_lg()
            .bg(rgb(0x292932))
            .occlude()
            .on_mouse_down_out(cx.listener(|s, _, _, cx| {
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
        let matches = |label: &str| Index::new(label, "", &[]).matches(&q);
        let mut rows = stack().id("rows").max_h(px(390.)).overflow_y_scroll();
        if matches!(m.kind, "添加至文件夹" | "收录位置" | "加入画布") {
            let boards = m.kind == "加入画布";
            let source = m.asset.clone();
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
                let a = source.clone();
                rows = rows.child(
                    button(("dest", n), label, cx, move |s, _, _| {
                        s.popup = None;
                        if let Some(a) = &a {
                            if boards {
                                s.open_board(id.clone());
                                s.add_item(Some(a));
                                s.save_board();
                            } else {
                                s.send(Command::Relocate(a.id.clone(), None, Some(id.clone())))
                            }
                        } else {
                            s.cg.folder = id.clone();
                        }
                    })
                    .truncate(),
                );
            }
        } else {
            let mut entries = match m.kind {
                "文件夹" => vec![
                    "新建子文件夹",
                    "新建同级文件夹",
                    "导入到此文件夹",
                    "打开当前目录",
                    "删除文件夹",
                ],
                "删除文件夹" => {
                    menu = menu.child(format!("删除 {} 及全部内容？", m.path));
                    vec!["确认移至回收站"]
                }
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
                    "在默认应用打开",
                    "在资源管理器定位",
                    "添加至文件夹",
                    if a.pinned { "取消置顶" } else { "置顶" },
                    "加入画布",
                    "重命名",
                ];
                if a.file_type == "image" {
                    entries.push("复制原图")
                }
                entries.extend([
                    "复制文件",
                    "复制文件路径",
                    if self.board.active.is_some() {
                        "从画布移除"
                    } else {
                        "删除到回收站"
                    },
                ]);
            }
            for (n, label) in entries.into_iter().enumerate().filter(|(_, l)| matches(l)) {
                let menu = m.clone();
                rows = rows.child(button(("entry", n), label, cx, move |s, w, cx| {
                    s.execute(menu.clone(), label, w, cx)
                }));
            }
        }
        menu.child(rows)
    }
    pub fn filter_bar(&self, cx: &Context<Self>) -> Div {
        let mut d = bar().flex_wrap().px_3().bg(rgb(0x222229));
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
                    s.filters.format = name.clone();
                    s.refresh()
                })
                .when(self.filters.format == *f, |b| b.text_color(rgb(0x38bdf8))),
            );
        }
        for i in 1usize..=5 {
            d = d.child(
                button(("stars", i), i.to_string(), cx, move |s, _, _| {
                    s.filters.stars = i as u8;
                    s.refresh()
                })
                .child(icon("star"))
                .when(self.filters.stars == i as u8, |b| {
                    b.text_color(rgb(0xfbbf24))
                }),
            );
        }
        let mut tags: Vec<_> = tags.into_iter().collect();
        tags.sort_by_key(|(t, n)| (std::cmp::Reverse(*n), *t));
        for (i, (t, _)) in tags.into_iter().take(8).enumerate() {
            let name = t.clone();
            d = d.child(
                button(("tagfilter", i), format!("#{t}"), cx, move |s, _, _| {
                    s.filters.tag = name.clone();
                    s.refresh()
                })
                .when(self.filters.tag == *t, |b| b.text_color(rgb(0x38bdf8))),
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
    fn drive_option(&mut self, n: usize) {
        if let Some(db) = &self.db {
            if let Err(e) = db.get_drive_config().and_then(|mut c| {
                match n {
                    0 => c.enabled ^= true,
                    1 => c.sync_deletions ^= true,
                    _ => {
                        c.delete_mode = if c.delete_mode == "trash" {
                            "permanent"
                        } else {
                            "trash"
                        }
                        .into()
                    }
                }
                db.save_drive_config(&c)
            }) {
                self.error(e)
            }
        }
    }
    pub fn settings_panel(&self, tab: usize, cx: &Context<Self>) -> Div {
        let mut tabs = bar();
        for (i, title) in ["本地存储", "Google Drive & 采集", "关于与版本"]
            .into_iter()
            .enumerate()
        {
            tabs = tabs.child(
                button(("tab", i), title, cx, move |s, _, _| s.settings = Some(i))
                    .when(tab == i, |b| b.bg(rgb(0x334554))),
            );
        }
        let mut panel =
            stack()
                .id("settings")
                .w(px(560.))
                .max_h(px(540.))
                .overflow_y_scroll()
                .p_5()
                .gap_3()
                .bg(rgb(0x222229))
                .rounded_xl()
                .shadow_lg()
                .child(tabs.child(div().flex_1()).child(
                    button("done", "", cx, |s, _, _| s.settings = None).child(icon("close")),
                ));
        match tab {
            0 => {
                panel = panel
                    .child(self.library.root.display().to_string())
                    .child(
                        bar()
                            .child(button("reveal", "打开目录", cx, |s, _, _| {
                                if let Err(e) = open::that_detached(&s.library.root) {
                                    s.error(e)
                                }
                            }))
                            .child(button("change", "浏览切换资产库", cx, |s, _, _| {
                                s.background(
                                    || Ok(rfd::FileDialog::new().pick_folder()),
                                    |s, p, _| {
                                        if let Some(p) = p {
                                            s.send(Command::Switch(p))
                                        }
                                    },
                                )
                            })),
                    )
                    .child(button(
                        "mode",
                        if self.modes.0 == ImportMode::Copy {
                            "复制入库"
                        } else {
                            "同盘移动入库"
                        },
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
                    .child(button(
                        "trash",
                        if self.modes.1 == LocalDeleteMode::Trash {
                            "删除时移至回收站"
                        } else {
                            "永久删除"
                        },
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
                    ))
                    .child("最近目录");
                if let Ok(cfg) = backend::config() {
                    if let Some(list) = cfg["recent_vaults"].as_array() {
                        for (i, path) in list.iter().filter_map(|p| p.as_str()).enumerate() {
                            let path = path.to_owned();
                            panel = panel.child(button(
                                ("recent", i),
                                path.clone(),
                                cx,
                                move |s, _, _| s.send(Command::Switch(path.clone().into())),
                            ));
                        }
                    }
                }
            }
            1 => {
                if let Some(c) = self.db.as_ref().and_then(|db| db.get_drive_config().ok()) {
                    panel = panel.child(format!(
                        "{}  {}  /{}",
                        if c.access_token.is_some() {
                            "已授权"
                        } else {
                            "未连接"
                        },
                        c.account_email.unwrap_or_default(),
                        c.root_folder_name
                    ));
                    for (i, label) in [
                        if c.enabled {
                            "同步已启用"
                        } else {
                            "同步已关闭"
                        },
                        if c.sync_deletions {
                            "同步删除"
                        } else {
                            "保留云端文件"
                        },
                        if c.delete_mode == "trash" {
                            "云端回收站"
                        } else {
                            "云端永久删除"
                        },
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        panel = panel.child(button(("drive", i), label, cx, move |s, _, _| {
                            s.drive_option(i)
                        }));
                    }
                }
                panel = panel
                    .child(button(
                        "cloud",
                        format!(
                            "网络收录优先直传云盘（零落盘防加密）  {}",
                            if self.cloud { "开" } else { "关" }
                        ),
                        cx,
                        |s, _, _| s.send(Command::Cloud(!s.cloud)),
                    ))
                    .child("共用已有授权和同步配置。GPUI 当前仅执行网络收录直传。");
            }
            _ => {
                panel = panel
                    .child(concat!(
                        "Folio v",
                        env!("CARGO_PKG_VERSION"),
                        "   Rust / GPUI"
                    ))
                    .child(if cfg!(windows) {
                        "Media Foundation · Windows PDF · FFmpeg 兜底"
                    } else {
                        "FFmpeg · PDF 正文阅读"
                    })
                    .child("Ctrl+F 检索    Ctrl+C 复制    Space 预览或播放    Esc 返回    F5 刷新");
            }
        }
        div()
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000099))
            .flex()
            .items_center()
            .justify_center()
            .child(panel)
    }
}
