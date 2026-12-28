use super::*;
use drag_out::{Badge, Originals};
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
pub(crate) fn bar() -> Div {
    div().flex().items_center().gap_1()
}
pub(crate) fn stack() -> Div {
    div().flex().flex_col().min_h_0()
}
pub(crate) fn button(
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
pub(crate) fn spec(a: &Asset) -> String {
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
    fn header(&self, w: &Window, cx: &Context<Self>) -> Div {
        let mut header = bar()
            .h(px(46.))
            .px_3()
            .flex_shrink_0()
            .bg(rgb(SIDE))
            .child(icons::logo())
            .child(
                div()
                    .w(px(154.))
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(
                button("grid", "", cx, |s, _, _| s.list = false)
                    .child(icon("grid").when(!self.list, |b| b.text_color(rgb(BLUE)))),
            )
            .child(
                button("list", "", cx, |s, _, _| s.list = true)
                    .child(icon("list").when(self.list, |b| b.text_color(rgb(BLUE)))),
            )
            .child(
                button("filters", "", cx, |s, _, _| s.filters.open ^= true)
                    .child(icon("filter").when(self.filters.open, |b| b.text_color(rgb(BLUE)))),
            );
        if self.selection.ids.len() == 2
            && self
                .library
                .assets
                .iter()
                .filter(|a| self.selection.ids.contains(&a.id))
                .all(|a| matches!(a.file_type.as_str(), "image" | "video"))
        {
            header = header.child(button("compare", "双屏对比", cx, |s, _, _| {
                s.leave();
                s.player.compare = true;
            }));
        }
        header
            .child(
                bar()
                    .bg(rgb(0x16161a))
                    .border_1()
                    .border_color(rgba(0xffffff1a))
                    .rounded_md()
                    .px_2()
                    .w(px(345.))
                    .child(icon("search"))
                    .child(div().flex_1().child(Input::new(&self.input)))
                    .when(!self.query.is_empty(), |b| {
                        b.child(
                            button("clear", "", cx, |s, w, cx| {
                                s.input.update(cx, |i, cx| i.set_value("", w, cx))
                            })
                            .child(icon("close")),
                        )
                    }),
            )
            .child(
                div()
                    .h_full()
                    .flex_1()
                    .window_control_area(WindowControlArea::Drag),
            )
            .child(button("gear", "", cx, |s, _, _| s.settings = Some(0)).child(icon("settings")))
            .child(button("min", "", cx, |_, w, _| w.minimize_window()).child(icon("min")))
            .child(
                button("max", "", cx, |_, w, _| w.zoom_window()).child(icon(if w.is_maximized() {
                    "restore"
                } else {
                    "max"
                })),
            )
            .child(button("close", "", cx, |_, w, _| w.remove_window()).child(icon("close")))
    }
    fn handle(&self, left: bool, cx: &Context<Self>) -> Stateful<Div> {
        let visible = if left { self.left } else { self.right };
        div()
            .id(if left { "left-grip" } else { "right-grip" })
            .absolute()
            .top(relative(0.5))
            .mt(px(-56.))
            .w(px(28.))
            .h(px(112.))
            .flex()
            .items_center()
            .when(left, |d| d.left_0())
            .when(!left, |d| d.right_0().justify_end())
            .opacity(0.08)
            .hover(|d| d.opacity(1.))
            .cursor_pointer()
            .child(
                bar()
                    .w(px(10.))
                    .h(px(64.))
                    .bg(rgb(0x373743))
                    .rounded_full()
                    .child(icon(if visible == left { "left" } else { "right" }).size(px(10.))),
            )
            .on_click(cx.listener(move |s, _, _, cx| {
                if !cx.has_active_drag() {
                    if left {
                        s.left ^= true
                    } else {
                        s.right ^= true
                    }
                    cx.notify();
                }
            }))
    }
    fn nav(&self, key: &str, title: &str, f: Filter, cx: &Context<Self>) -> Stateful<Div> {
        let selected = self.filter == f && self.board.active.is_none() && !self.cg.open;
        let target = match &f {
            Filter::Loose => Some(String::new()),
            Filter::Folder(p) => Some(p.clone()),
            _ => None,
        };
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
                if s.filter != f {
                    s.scroll = Default::default();
                }
                s.leave();
                s.filter = f.clone();
                s.preview = false;
                s.refresh();
            },
        )
        .flex_1()
        .min_w_0()
        .when_some(target, |d, path| {
            d.drag_over::<Originals>(|style, _, _, _| style.bg(rgb(0x30546b)))
                .on_drop(cx.listener(move |s, items: &Originals, _, cx| {
                    if let Some((_, id)) = s.paths().into_iter().find(|(p, _)| *p == path) {
                        let ids: Vec<_> = items
                            .0
                            .iter()
                            .filter(|a| a.folder_id != id)
                            .map(|a| a.id.clone())
                            .collect();
                        if !ids.is_empty() {
                            s.send(Command::Move(ids, id));
                        }
                        cx.notify();
                    }
                }))
        })
        .when(selected, |d| d.bg(rgba(0x38bdf81c)).text_color(rgb(BLUE)))
        .when(key == "*" || key.is_empty(), |b| {
            b.child(icon(if key == "*" { "all" } else { "loose" }))
        })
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
            let tint = u32::from_str_radix(node.color.trim_start_matches('#'), 16).unwrap_or(BLUE);
            let mut item = bar().pl(px(depth * 12.)).h(px(32.)).flex_shrink_0();
            if node.children.is_empty() {
                item = item.child(
                    div()
                        .w(px(26.))
                        .text_center()
                        .text_color(rgb(BLUE))
                        .child(icon("folder").text_color(rgb(tint))),
                );
            } else {
                item = item
                    .child(
                        button(
                            SharedString::from(format!("tree:{id}")),
                            "",
                            cx,
                            move |s, _, _| {
                                if !s.collapsed.remove(&id) {
                                    s.collapsed.insert(id.clone());
                                }
                            },
                        )
                        .child(icon(if closed { "right" } else { "down" }))
                        .text_color(rgb(BLUE)),
                    )
                    .child(icon("folder").text_color(rgb(tint)));
            }
            let path = node.relative_path.clone();
            rows.push(
                item.text_color(rgb(tint))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                            cx.stop_propagation();
                            s.menu("文件夹", None, path.clone(), e.position, w, cx)
                        }),
                    )
                    .child(self.nav(
                        &format!("/{}", node.relative_path),
                        &node.name,
                        Filter::Folder(node.relative_path.clone()),
                        cx,
                    )),
            );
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
            .child(
                button("cg", "", cx, |s, w, cx| {
                    s.leave();
                    s.cg.open = true;
                    s.cg.folder = s
                        .paths()
                        .into_iter()
                        .find(|(p, _)| *p == s.filter.target())
                        .map(|(_, id)| id)
                        .unwrap_or_default();
                    s.edit(String::new(), w, cx)
                })
                .child(icon("cg").text_color(rgb(BLUE)))
                .child("CG 探索")
                .text_color(rgb(BLUE)),
            )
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
                    .child(icon(key).text_color(rgb(color(key))))
                    .child(self.nav(key, title, Filter::Kind(key.into()), cx)),
            );
        }
        side.child(self.board_list(cx))
            .child(
                bar()
                    .mt_2()
                    .pl_2()
                    .text_color(rgb(DIM))
                    .child(div().flex_1().child("文件夹"))
                    .child(
                        button("new", "", cx, |s, _, _| {
                            s.send(Command::Folder(s.filter.target()))
                        })
                        .child(icon("add")),
                    ),
            )
            .children(self.folders(&self.library.folders, 0., cx))
    }
    pub(crate) fn artwork(&mut self, a: &Arc<Asset>, large: bool) -> Div {
        let d = stack()
            .size_full()
            .items_center()
            .justify_center()
            .overflow_hidden();
        match self.decoder.get(a, large) {
            Some(Media::Picture(pic)) => {
                d.child(img(pic).size_full().object_fit(ObjectFit::Contain))
            }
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
        let context = a.clone();
        let drag = Originals(if selected && self.selection.ids.len() > 1 {
            self.library
                .assets
                .iter()
                .filter(|a| self.selection.ids.contains(&a.id))
                .cloned()
                .collect()
        } else {
            vec![a.clone()]
        });
        let mut tile = div()
            .id(("tile", i))
            .on_drag(drag, |items, _, _, cx| cx.new(|_| Badge(items.0.len())))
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
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    s.selection.select(context.id.clone(), false);
                    s.menu(
                        "素材",
                        Some(context.clone()),
                        String::new(),
                        e.position,
                        w,
                        cx,
                    )
                }),
            )
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                .child(div().flex_1().min_h_0().child(if a.file_type == "video" {
                    self.hover_video(a.clone(), cx)
                } else {
                    self.artwork(&a, false)
                }))
                .child(
                    bar()
                        .px_1()
                        .when(a.pinned, |d| d.child(icon("pin")))
                        .child(div().flex_1().truncate().child(a.name.clone())),
                );
        }
        tile
    }
    pub(crate) fn actions(&self, a: &Asset, area: &'static str, cx: &Context<Self>) -> Div {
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
                .child(icon("open"))
                .bg(rgb(CARD))
                .text_color(rgb(BLUE)),
            )
            .child(
                button(
                    SharedString::from(format!("{area}-locate")),
                    "在资源管理器定位",
                    cx,
                    move |_, _, cx| cx.reveal_path(std::path::Path::new(&reveal)),
                )
                .child(icon("locate")),
            )
    }
    fn center(&mut self, current: Option<&Arc<Asset>>, w: &Window, cx: &mut Context<Self>) -> Div {
        if self.player.compare {
            let items: Vec<_> = self
                .library
                .assets
                .iter()
                .filter(|a| self.selection.ids.contains(&a.id))
                .cloned()
                .collect();
            if items.len() == 2 {
                return self.cinema(items, cx);
            }
            self.player.compare = false;
        }
        if let Some(a) = current.filter(|a| self.preview && a.file_type == "video") {
            return self.cinema(vec![a.clone()], cx);
        }
        self.player.clear(cx);
        if self.board.active.is_some() {
            return self.board_view(cx);
        }
        if self.cg.open {
            return self.discover_view(cx);
        }
        let center = stack().flex_1().min_w_0().h_full().p_2();
        if let Some(a) = current.filter(|_| self.preview) {
            return center
                .child(
                    bar()
                        .child(button("back", "返回", cx, |s, _, _| s.preview = false))
                        .child(div().flex_1().truncate().child(a.name.clone())),
                )
                .child(if a.file_type == "doc" {
                    self.document(a, w, cx)
                } else {
                    div().flex_1().min_h_0().child(self.artwork(a, true))
                })
                .child(bar().justify_center().child(spec(a)))
                .child(self.actions(a, "preview", cx).justify_center());
        }
        let center = center
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    s.menu("空白", None, s.filter.target(), e.position, w, cx)
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, w, cx| {
                    w.focus(&s.focus);
                    if e.click_count == 2 {
                        s.choose(s.filter.target(), cx)
                    }
                }),
            );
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
        if self.reveal {
            if let Some(i) = self.current() {
                self.scroll.scroll_to_item(i / cols, ScrollStrategy::Center);
            }
            self.reveal = false;
        }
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
            .track_scroll(self.scroll.clone())
            .size_full(),
        )
    }
}
impl Render for Studio {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.selected_asset();
        let mut body = div().flex().flex_1().min_h_0();
        if self.left {
            body = body.child(self.sidebar(cx));
        }
        let mut middle = div()
            .relative()
            .flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(self.center(current.as_ref(), w, cx));
        if !cx.has_active_drag() {
            middle = middle
                .child(self.handle(true, cx))
                .child(self.handle(false, cx));
        }
        body = body.child(middle);
        if self.right {
            body = body.child(self.inspector(current.as_ref(), w, cx));
        }
        let mut root = stack()
            .relative()
            .size_full()
            .bg(rgb(0x16161a))
            .text_color(rgb(0xe4e4ed))
            .text_size(px(13.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, _| {
                if e.pressed_button == Some(MouseButton::Left) {
                    s.player.drag_seek(e.position.x, false)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, e: &MouseUpEvent, _, _| s.player.drag_seek(e.position.x, true)),
            )
            .on_drop(cx.listener(|s, paths: &ExternalPaths, _, cx| {
                s.import(paths.paths());
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, _| s.end_drag()))
            .on_mouse_up(MouseButton::Middle, cx.listener(|s, _, _, _| s.end_drag()))
            .child(self.header(w, cx))
            .when(self.filters.open, |v| v.child(self.filter_bar(cx)))
            .child(body);
        #[cfg(windows)]
        {
            root = root.on_drag_move::<Originals>(drag_out::native);
        }
        if let Some(tab) = self.settings {
            root = root.child(self.settings_panel(tab, cx));
        }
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
            let mut panel =
                popup.child(bar().child(div().flex_1().child(label.clone())).child(
                    button("dismiss", "", cx, |s, _, _| s.status = None).child(icon("close")),
                ));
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
        if let Some((label, _)) = self.toast {
            root = root.child(
                div()
                    .absolute()
                    .bottom_4()
                    .left(relative(0.45))
                    .p_3()
                    .bg(rgb(CARD))
                    .child(label),
            );
        }
        if let Some(m) = &self.popup {
            root = root.child(self.context_menu(m, w, cx));
        }
        root
    }
}
