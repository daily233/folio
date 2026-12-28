use super::*;
use folio_core::models::FolderNode;
use gpui_component::input::Input;
use media::Media;
const SIDE: u32 = 0x1d1d22;
const CARD: u32 = 0x202026;
const BLUE: u32 = 0x38bdf8;
const DIM: u32 = 0x9ca3b4;
fn line() -> Rgba {
    rgba(0xffffff14)
}
fn bar() -> Div {
    div().flex().items_center().gap_1()
}
fn stack() -> Div {
    div().flex().flex_col().min_h_0()
}
fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Studio>,
    action: impl Fn(&mut Studio, &mut Window, &mut Context<Studio>) + 'static,
) -> Stateful<Div> {
    bar()
        .id(id)
        .h(px(30.))
        .px_2()
        .rounded_md()
        .cursor_pointer()
        .flex_shrink_0()
        .hover(|s| s.bg(line()).text_color(rgb(BLUE)))
        .child(label.into())
        .on_click(cx.listener(move |s, _, w, cx| {
            w.focus(&s.focus);
            action(s, w, cx);
            cx.notify();
        }))
}
fn size_label(a: &Asset) -> String {
    if a.size_bytes < 1048576 {
        format!("{:.1} KB", a.size_bytes as f64 / 1024.)
    } else {
        format!("{:.1} MB", a.size_bytes as f64 / 1048576.)
    }
}
fn spec(a: &Asset) -> String {
    let mut info = vec![a.format.clone(), size_label(a)];
    if let (Some(w), Some(h)) = (a.width, a.height) {
        info.push(format!("{w} × {h}"));
    }
    if let Some(d) = a.duration_sec {
        info.push(format!("{d:.1} s"));
    }
    info.extend(a.codec.clone());
    info.extend(a.fps.clone());
    info.join("  ·  ")
}
fn color(t: &str) -> u32 {
    match t {
        "video" => 0xc084fc,
        "doc" => BLUE,
        "project" => 0xfb923c,
        "audio" => 0x34d399,
        "model3d" => 0xf472b6,
        _ => 0x60a5fa,
    }
}
impl Studio {
    fn header(&self, cx: &Context<Self>) -> Div {
        let copy = self.modes.0 == ImportMode::Copy;
        let trash = self.modes.1 == LocalDeleteMode::Trash;
        let mark = stack()
            .gap(px(3.))
            .child(div().w(px(18.)).h(px(5.)).bg(rgb(BLUE)))
            .child(div().w(px(13.)).h(px(5.)).bg(rgb(BLUE)))
            .child(div().size(px(5.)).bg(rgb(BLUE)));
        bar()
            .gap_0()
            .h(px(44.))
            .flex_shrink_0()
            .bg(rgb(SIDE))
            .border_b_1()
            .border_color(line())
            .child(
                bar()
                    .w(px(if self.left { 228. } else { 84. }))
                    .flex_shrink_0()
                    .pl_4()
                    .pr_2()
                    .child(mark)
                    .when(self.left, |d| {
                        d.child(
                            div()
                                .pl_1()
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .child("Folio"),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(button("left", "◧", cx, |s, _, _| s.left = !s.left)),
            )
            .child(
                bar()
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .child(
                        div()
                            .flex_1()
                            .h(px(32.))
                            .line_height(px(32.))
                            .truncate()
                            .window_control_area(WindowControlArea::Drag)
                            .child(format!("{}   {}", self.title, self.visible.len())),
                    )
                    .child(button(
                        "view",
                        if self.list {
                            "▦ 网格"
                        } else {
                            "☷ 列表"
                        },
                        cx,
                        |s, _, _| s.list = !s.list,
                    ))
                    .child(div().w(px(180.)).child(Input::new(&self.input)))
                    .child(button(
                        "mode",
                        if copy { "复制" } else { "移动" },
                        cx,
                        move |s, _, _| {
                            s.send(Command::Settings(Modes(
                                if copy {
                                    ImportMode::Move
                                } else {
                                    ImportMode::Copy
                                },
                                s.modes.1,
                            )))
                        },
                    ))
                    .child(
                        button(
                            "trash",
                            if trash { "回收站" } else { "永久删除" },
                            cx,
                            move |s, _, _| {
                                s.send(Command::Settings(Modes(
                                    s.modes.0,
                                    if trash {
                                        LocalDeleteMode::Permanent
                                    } else {
                                        LocalDeleteMode::Trash
                                    },
                                )))
                            },
                        )
                        .when(!trash, |d| d.text_color(rgb(0xfb7185))),
                    )
                    .child(
                        button("import", "＋ 导入", cx, |s, _, cx| {
                            let target = s.filter.target();
                            let mode = s.modes.0;
                            cx.spawn(async move |view, cx| {
                                if let Some(files) = rfd::AsyncFileDialog::new().pick_files().await
                                {
                                    let _ = view.update(cx, |s, cx| {
                                        s.send(Command::Import(
                                            target,
                                            files
                                                .iter()
                                                .map(|f| f.path().to_string_lossy().into_owned())
                                                .collect(),
                                            mode,
                                        ));
                                        cx.notify();
                                    });
                                }
                            })
                            .detach();
                        })
                        .text_color(rgb(BLUE)),
                    ),
            )
            .child(
                bar()
                    .w(px(if self.right { 268. } else { 170. }))
                    .flex_shrink_0()
                    .px_2()
                    .child(button("right", "◨", cx, |s, _, _| s.right = !s.right))
                    .child(
                        div()
                            .flex_1()
                            .h(px(40.))
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(button("min", "─", cx, |_, w, _| w.minimize_window()))
                    .child(button("max", "□", cx, |_, w, _| w.zoom_window()))
                    .child(
                        button("close", "✕", cx, |_, w, _| w.remove_window())
                            .text_color(rgb(0xfda4af)),
                    ),
            )
    }
    fn nav(&self, key: &str, title: &str, f: Filter, cx: &Context<Self>) -> Stateful<Div> {
        let selected = self.filter == f;
        let label = title.to_string();
        let count = self.counts.get(key).copied().unwrap_or_default();
        button(
            SharedString::from(format!("nav:{key}")),
            "",
            cx,
            move |s, _, _| {
                s.title = if let Filter::Folder(p) = &f {
                    p.replace('/', "  /  ")
                } else {
                    label.clone()
                };
                s.filter = f.clone();
                s.preview = false;
                s.refresh();
            },
        )
        .flex_1()
        .min_w_0()
        .when(selected, |d| d.bg(rgba(0x38bdf81c)).text_color(rgb(BLUE)))
        .child(div().flex_1().truncate().child(title.to_string()))
        .child(
            div()
                .text_xs()
                .text_color(rgb(DIM))
                .child(count.to_string()),
        )
    }
    fn folders(&self, nodes: &[FolderNode], depth: f32, cx: &Context<Self>) -> Vec<Div> {
        let mut rows = Vec::new();
        for node in nodes {
            let id = node.id.clone();
            let closed = self.collapsed.contains(&id);
            let mut item = bar().pl(px(depth * 12.)).h(px(32.)).flex_shrink_0();
            if node.children.is_empty() {
                item = item.child(
                    div()
                        .w(px(26.))
                        .text_center()
                        .text_color(rgb(BLUE))
                        .child("▱"),
                );
            } else {
                item = item.child(
                    button(
                        SharedString::from(format!("tree:{id}")),
                        if closed { "›" } else { "⌄" },
                        cx,
                        move |s, _, _| {
                            if !s.collapsed.remove(&id) {
                                s.collapsed.insert(id.clone());
                            }
                        },
                    )
                    .text_color(rgb(BLUE)),
                );
            }
            rows.push(item.child(self.nav(
                &format!("/{}", node.relative_path),
                &node.name,
                Filter::Folder(node.relative_path.clone()),
                cx,
            )));
            if !closed {
                rows.extend(self.folders(&node.children, depth + 1., cx));
            }
        }
        rows
    }
    fn sidebar(&self, cx: &Context<Self>) -> Stateful<Div> {
        let mut side = stack()
            .id("sidebar")
            .w(px(228.))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(SIDE))
            .p_2()
            .gap_1()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(line())
            .child(bar().child(self.nav("*", "全部", Filter::All, cx)))
            .child(bar().child(self.nav("", "未分类", Filter::Loose, cx)))
            .child(div().p_2().text_color(rgb(DIM)).text_xs().child("文件类型"));
        for (key, title) in [
            ("image", "图片"),
            ("video", "视频"),
            ("doc", "文档"),
            ("model3d", "3D 模型"),
            ("project", "工程"),
            ("audio", "音频"),
        ] {
            side = side.child(
                bar()
                    .pl_2()
                    .child(
                        div()
                            .size(px(9.))
                            .rounded_sm()
                            .border_1()
                            .border_color(rgb(color(key))),
                    )
                    .child(self.nav(key, title, Filter::Kind(key.into()), cx)),
            );
        }
        side.child(
            bar()
                .mt_2()
                .pl_2()
                .text_color(rgb(DIM))
                .child(div().flex_1().child("文件夹"))
                .child(button("new", "＋", cx, |s, _, _| {
                    s.send(Command::Folder(s.filter.target()))
                })),
        )
        .children(self.folders(&self.library.folders, 0., cx))
    }
    fn artwork(&mut self, a: &Arc<Asset>, large: bool) -> Div {
        let d = stack()
            .size_full()
            .items_center()
            .justify_center()
            .overflow_hidden();
        match self.decoder.get(a, large) {
            Some(Media::Picture(pic)) => {
                d.child(img(pic).size_full().object_fit(ObjectFit::Contain))
            }
            Some(Media::Text(text)) => d.child(
                div()
                    .id("document")
                    .size_full()
                    .overflow_y_scroll()
                    .p_5()
                    .text_sm()
                    .child(text),
            ),
            Some(Media::Fallback) => d
                .gap_2()
                .child(
                    div()
                        .text_lg()
                        .text_color(rgb(color(&a.file_type)))
                        .child(a.format.clone()),
                )
                .child(div().text_xs().text_color(rgb(DIM)).child(size_label(a))),
            None => d.text_color(rgb(DIM)).child("…"),
        }
    }
    fn tile(&mut self, i: usize, cx: &Context<Self>) -> Stateful<Div> {
        let a = self.library.assets[self.visible[i]].clone();
        let selected = self.selection.ids.contains(&a.id);
        let id = a.id.clone();
        let picture = a.file_type == "image";
        let mut tile = div()
            .id(("tile", i))
            .flex()
            .p_1()
            .gap_2()
            .rounded_md()
            .size_full()
            .overflow_hidden()
            .cursor_pointer()
            .bg(rgb(CARD))
            .border_1()
            .border_color(if selected { rgb(BLUE) } else { line() })
            .hover(|d| d.bg(rgb(0x292931)))
            .on_click(cx.listener(move |s, e: &ClickEvent, w, cx| {
                w.focus(&s.focus);
                let multi = e.modifiers().control || e.modifiers().shift;
                s.preview = !multi && (!picture || s.selection.current.as_ref() == Some(&id));
                s.selection.select(id.clone(), multi);
                s.confirm = false;
                cx.notify();
            }));
        if self.list {
            tile = tile
                .items_center()
                .child(
                    div()
                        .w(px(64.))
                        .text_color(rgb(color(&a.file_type)))
                        .child(a.format.clone()),
                )
                .child(div().flex_1().truncate().child(a.name.clone()))
                .child(div().text_color(rgb(DIM)).child(size_label(&a)));
        } else {
            tile = tile
                .flex_col()
                .when(!picture, |d| {
                    d.child(
                        div()
                            .w_full()
                            .h(px(2.))
                            .flex_shrink_0()
                            .bg(rgb(color(&a.file_type))),
                    )
                })
                .child(div().flex_1().min_h_0().child(self.artwork(&a, false)))
                .child(div().px_1().truncate().child(format!(
                    "{}{}",
                    if a.pinned { "◆  " } else { "" },
                    a.name
                )));
        }
        tile
    }
    fn actions(&self, a: &Asset, area: &'static str, cx: &Context<Self>) -> Div {
        let path = a.abs_path.clone();
        let reveal = path.clone();
        bar()
            .child(
                button(
                    SharedString::from(format!("{area}-open")),
                    "在默认应用打开",
                    cx,
                    move |s, _, _| {
                        if let Err(e) = open::that_detached(&path) {
                            s.status = Some((e.to_string(), 0, 0));
                        }
                    },
                )
                .bg(rgb(CARD))
                .text_color(rgb(BLUE)),
            )
            .child(button(
                SharedString::from(format!("{area}-locate")),
                "在资源管理器定位",
                cx,
                move |_, _, cx| cx.reveal_path(std::path::Path::new(&reveal)),
            ))
    }
    fn inspector(&mut self, current: Option<&Arc<Asset>>, cx: &Context<Self>) -> Stateful<Div> {
        let panel = stack()
            .id("details")
            .h_full()
            .w(px(268.))
            .flex_shrink_0()
            .p_3()
            .gap_3()
            .overflow_y_scroll()
            .bg(rgb(SIDE))
            .border_l_1()
            .border_color(line());
        let Some(a) = current else {
            return panel.text_color(rgb(DIM)).child("素材信息");
        };
        let id = a.id.clone();
        let pinned = a.pinned;
        let folder = std::path::Path::new(&a.relative_path)
            .parent()
            .and_then(|p| p.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("根目录");
        let mut palette = bar()
            .gap_0()
            .h(px(12.))
            .flex_shrink_0()
            .rounded_sm()
            .overflow_hidden();
        for hex in &a.palette {
            if let Ok(code) = u32::from_str_radix(hex.trim_start_matches('#'), 16) {
                palette = palette.child(div().h_full().flex_1().bg(rgb(code)));
            }
        }
        panel
            .child(
                div()
                    .h(px(158.))
                    .flex_shrink_0()
                    .bg(rgb(CARD))
                    .rounded_md()
                    .child(self.artwork(a, false)),
            )
            .child(palette)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(a.name.clone()),
            )
            .child(format!("目录    {folder}"))
            .child(div().text_color(rgb(BLUE)).child(if a.tags.is_empty() {
                "标签    —".to_string()
            } else {
                format!("#{}", a.tags.join("   #"))
            }))
            .child(
                div()
                    .p_2()
                    .bg(rgb(CARD))
                    .rounded_md()
                    .child(if a.note.is_empty() {
                        "备注    —".to_string()
                    } else {
                        a.note.clone()
                    }),
            )
            .child(spec(a))
            .child(
                div()
                    .text_color(rgb(DIM))
                    .text_xs()
                    .child(a.abs_path.clone()),
            )
            .child(self.actions(a, "info", cx))
            .child(
                bar()
                    .child(button(
                        "pin",
                        if pinned { "取消置顶" } else { "置顶" },
                        cx,
                        move |s, _, _| s.send(Command::Pin(id.clone(), !pinned)),
                    ))
                    .child(
                        button(
                            "remove",
                            format!("删除 ({})", self.selection.ids.len()),
                            cx,
                            |s, _, _| s.delete(),
                        )
                        .text_color(rgb(0xfb7185)),
                    ),
            )
    }
    fn center(&mut self, current: Option<&Arc<Asset>>, w: &Window, cx: &Context<Self>) -> Div {
        let center = stack().flex_1().min_w_0().h_full().p_2();
        if let Some(a) = current.filter(|_| self.preview) {
            return center
                .child(
                    bar()
                        .child(button("back", "‹ 返回", cx, |s, _, _| {
                            s.preview = false
                        }))
                        .child(div().flex_1().truncate().child(a.name.clone())),
                )
                .child(div().flex_1().min_h_0().child(self.artwork(a, true)))
                .child(bar().justify_center().child(spec(a)))
                .child(self.actions(a, "preview", cx).justify_center());
        }
        if self.visible.is_empty() {
            return center
                .items_center()
                .justify_center()
                .text_color(rgb(DIM))
                .child(if self.query.is_empty() {
                    "拖入文件或文件夹"
                } else {
                    "没有匹配的素材"
                });
        }
        let width = f32::from(w.viewport_size().width)
            - 16.
            - if self.left { 228. } else { 0. }
            - if self.right { 268. } else { 0. };
        let cols = columns(width, self.list);
        let rows = self.visible.len().div_ceil(cols);
        center.child(
            uniform_list(
                "assets",
                rows,
                cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|r| {
                            let mut d =
                                div().flex().w_full().h(px(if s.list { 42. } else { 188. }));
                            for i in row(r, cols, s.visible.len()) {
                                d = d.child(
                                    div()
                                        .w(relative(1. / cols as f32))
                                        .h_full()
                                        .p_1()
                                        .child(s.tile(i, cx)),
                                );
                            }
                            d
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .size_full(),
        )
    }
}
impl Render for Studio {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self
            .current()
            .map(|i| self.library.assets[self.visible[i]].clone());
        let mut body = div().flex().flex_1().min_h_0();
        if self.left {
            body = body.child(self.sidebar(cx));
        }
        body = body.child(self.center(current.as_ref(), w, cx));
        if self.right {
            body = body.child(self.inspector(current.as_ref(), cx));
        }
        let mut root = stack()
            .relative()
            .size_full()
            .bg(rgb(0x16161a))
            .text_color(rgb(0xe4e4ed))
            .text_size(px(13.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, _, cx| {
                s.import(paths.paths());
                cx.notify();
            }))
            .child(self.header(cx))
            .child(body);
        let popup = stack()
            .absolute()
            .bottom_4()
            .right_4()
            .w(px(280.))
            .p_3()
            .rounded_lg()
            .bg(rgb(CARD))
            .border_1()
            .border_color(line())
            .shadow_lg();
        if self.confirm {
            root = root.child(
                popup
                    .child(format!(
                        "永久删除 {} 项？操作无法撤销",
                        self.selection.ids.len()
                    ))
                    .child(
                        bar()
                            .child(button("cancel", "取消", cx, |s, _, _| s.confirm = false))
                            .child(
                                button("confirm", "永久删除", cx, |s, _, _| s.delete())
                                    .text_color(rgb(0xfb7185)),
                            ),
                    ),
            );
        } else if let Some((label, n, total)) = &self.status {
            let mut panel = popup.child(
                bar()
                    .child(div().flex_1().child(label.clone()))
                    .child(button("dismiss", "×", cx, |s, _, _| s.status = None)),
            );
            if *total > 0 {
                panel = panel.child(format!("{n} / {total}")).child(
                    div().h(px(3.)).bg(line()).child(
                        div()
                            .h_full()
                            .w(relative(*n as f32 / *total as f32))
                            .bg(rgb(BLUE)),
                    ),
                );
            }
            root = root.child(panel);
        }
        root
    }
}
