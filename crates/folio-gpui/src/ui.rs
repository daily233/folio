use super::*;
use board::archive::ExportState;
use drag_out::{Badge, Originals};
use folio_core::models::FolderNode;
use gpui_component::input::Input;
use media::Media;
const SIDE: u32 = 0x1d1d22;
const CARD: u32 = 0x202026;
const BLUE: u32 = 0x38bdf8;
const DIM: u32 = 0x9ca3b4;
fn pin_badge(label: bool) -> Div {
    bar()
        .rounded_md()
        .bg(rgb(0xf59e0b))
        .text_color(rgb(0x241601))
        .px_1()
        .py_0p5()
        .text_xs()
        .child(icon(controls::action_icon("置顶")))
        .when(label, |b| b.child("置顶"))
}
fn line() -> Rgba {
    rgba(0xffffff14)
}
pub(crate) fn bar() -> Div {
    div().flex().items_center().gap_1()
}
pub(crate) fn stack() -> Div {
    div().flex().flex_col().min_h_0()
}
pub(crate) fn action_button(
    id: impl Into<ElementId>,
    label: &'static str,
    cx: &Context<Studio>,
    action: impl Fn(&mut Studio, &mut Window, &mut Context<Studio>) + 'static,
) -> Stateful<Div> {
    button(id, "", cx, action)
        .child(icon(controls::action_icon(label)))
        .child(label)
}

pub(crate) fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Studio>,
    action: impl Fn(&mut Studio, &mut Window, &mut Context<Studio>) + 'static,
) -> Stateful<Div> {
    button_base(id, label, cx, action).hover(|s| s.bg(line()).text_color(rgb(BLUE)))
}
pub(crate) fn button_base(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &Context<Studio>,
    action: impl Fn(&mut Studio, &mut Window, &mut Context<Studio>) + 'static,
) -> Stateful<Div> {
    let label = label.into();
    bar()
        .gap_1p5()
        .id(id)
        .h(px(30.))
        .px_2()
        .rounded_md()
        .cursor_pointer()
        .flex_shrink_0()
        .when(!label.is_empty(), |b| b.child(label))
        .on_click(cx.listener(move |s, _, w, cx| {
            cx.stop_propagation();
            w.focus(&s.focus);
            action(s, w, cx);
            cx.notify();
        }))
}
pub fn inset() -> Div {
    stack()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .bg(rgb(0x15151a))
        .rounded_lg()
        .border_1()
        .border_color(rgba(0xffffff10))
        .p_4()
        .gap_3()
}
pub fn heading(text: &'static str) -> Div {
    div().text_xs().text_color(rgb(0x8e92a4)).child(text)
}
pub fn primary(b: Stateful<Div>) -> Stateful<Div> {
    b.bg(rgb(BLUE))
        .text_color(rgb(0x082331))
        .hover(|s| s.bg(rgb(0x7dd3fc)).text_color(rgb(0x082331)))
}
pub fn toggle(
    id: impl Into<ElementId>,
    title: &'static str,
    hint: &'static str,
    on: bool,
    cx: &Context<Studio>,
    f: impl Fn(&mut Studio, &mut Window, &mut Context<Studio>) + 'static,
) -> Div {
    bar()
        .child(stack().flex_1().gap_1().child(title).child(heading(hint)))
        .child(
            button(id, "", cx, f)
                .w(px(38.))
                .h(px(22.))
                .px(px(3.))
                .rounded_full()
                .bg(rgb(if on { BLUE } else { 0x32333d }))
                .when(on, |b| b.justify_end())
                .hover(|s| s.bg(rgb(if on { 0x7dd3fc } else { 0x474855 })))
                .child(div().rounded_full().size(px(16.)).bg(rgb(0xffffff))),
        )
}
// GPUI 0.2 uses the previous mouse hit test for WM_NCHITTEST. Handle client
// clicks too, and defer the native move loop until GPUI returns from dispatch.
#[cfg(windows)]
fn move_caption(w: &Window) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows::Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        UI::{Input::KeyboardAndMouse::ReleaseCapture, WindowsAndMessaging::*},
    };
    let Ok(handle) = HasWindowHandle::window_handle(w) else {
        return;
    };
    let RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return;
    };
    // This is the live window on the UI thread. No borrowed data crosses the message queue.
    unsafe {
        let _ = ReleaseCapture();
        let _ = PostMessageW(
            Some(HWND(raw.hwnd.get() as *mut _)),
            WM_SYSCOMMAND,
            WPARAM((SC_MOVE | HTCAPTION) as usize),
            LPARAM(0),
        );
    }
}
#[cfg(not(windows))]
fn move_caption(w: &Window) {
    w.start_window_move()
}
// On Windows GPUI's native HTMAXBUTTON handles both SW_NORMAL and SW_MAXIMIZE.
// Register no click listener there, so the NC mouse-up reaches the native handler.
fn caption(id: &'static str, area: WindowControlArea, glyph: &'static str) -> Stateful<Div> {
    bar()
        .id(id)
        .occlude()
        .h_full()
        .w(px(46.))
        .flex_shrink_0()
        .justify_center()
        .hover(move |s| s.bg(rgb(if id == "close" { 0xe81123 } else { 0x36363f })))
        .when(cfg!(windows), |d| d.window_control_area(area))
        .when(!cfg!(windows), |d| {
            d.on_click(move |_, w, _| match id {
                "min" => w.minimize_window(),
                "max" => w.zoom_window(),
                _ => w.remove_window(),
            })
        })
        .child(icon(glyph))
}
pub fn fallback(a: &Asset, n: usize, cx: &Context<Studio>) -> Div {
    let path = a.abs_path.clone();
    inset()
        .items_center()
        .justify_center()
        .child(heading("此格式暂不支持内置预览"))
        .when(a.file_type == "video", |d| {
            d.child(video::codecs::control(n + 2, cx))
        })
        .child(primary(
            button(("fallback", n), "", cx, move |s, _, _| {
                s.open_asset_default(&path)
            })
            .child(icon(controls::action_icon("在默认应用打开")))
            .child("在默认应用打开"),
        ))
}
pub fn size_label(a: &Asset) -> String {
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
pub fn color(t: &str) -> u32 {
    match t {
        "video" => 0xc084fc,
        "doc" => BLUE,
        "project" => 0xfb923c,
        "audio" => 0x34d399,
        "model3d" => 0xf472b6,
        _ => 0x60a5fa,
    }
}
fn dot() -> Div {
    div()
        .absolute()
        .right(px(4.))
        .top(px(4.))
        .size(px(7.))
        .rounded_full()
        .bg(rgb(BLUE))
        .border_1()
        .border_color(rgb(SIDE))
}
pub fn dimensions(a: &Asset) -> String {
    let mut parts = vec![];
    if let (Some(w), Some(h)) = (a.width, a.height) {
        parts.push(format!("{w} × {h}"))
    }
    if let Some(d) = a.duration_sec {
        let sec = d as u64;
        parts.push(format!("{}:{:02}", sec / 60, sec % 60))
    }
    parts.join(" · ")
}
pub fn format_badge(a: &Asset) -> Div {
    bar()
        .flex_shrink_0()
        .px_2()
        .py(px(2.))
        .bg(line())
        .rounded_full()
        .text_xs()
        .child(
            div()
                .size(px(6.))
                .rounded_full()
                .bg(rgb(color(&a.file_type))),
        )
        .child(a.format.clone())
}
fn structure(a: &Asset, mini: bool) -> Div {
    let tint = color(&a.file_type);
    let mut card = stack()
        .size_full()
        .bg(rgb(0x19191f))
        .rounded_md()
        .overflow_hidden()
        .border_t_2()
        .border_color(rgb(tint))
        .items_center()
        .justify_center();
    if mini {
        return card.child(
            div()
                .text_size(px(10.))
                .text_color(rgb(tint))
                .child(a.format.clone()),
        );
    }
    let mut drawing = stack().gap_1().w(px(64.)).items_center();
    match a.file_type.as_str() {
        "audio" => {
            let mut wave = bar().h(px(32.)).gap(px(3.));
            for h in [6., 14., 22., 9., 29., 18., 8., 22., 15., 8., 4.] {
                wave = wave.child(div().w(px(2.)).h(px(h)).rounded_full().bg(rgb(tint)))
            }
            drawing = drawing.child(wave)
        }
        "model3d" | "project" => {
            drawing = drawing.child(
                icon(if a.file_type == "model3d" {
                    "cube3d"
                } else {
                    "layers"
                })
                .size(px(32.))
                .text_color(rgb(tint)),
            )
        }
        _ if matches!(a.format.as_str(), "XLSX" | "XLS" | "CSV" | "ODS") => {
            for i in 0..3 {
                let mut row = bar();
                for _ in 0..4 {
                    row = row.child(div().w(px(11.)).h(px(6.)).rounded_sm().bg(rgb(if i == 0 {
                        tint
                    } else {
                        0x404451
                    })))
                }
                drawing = drawing.child(row)
            }
        }
        _ => {
            drawing = drawing.items_start();
            for (i, width) in [36., 60., 54., 42.].into_iter().enumerate() {
                drawing = drawing.child(
                    div()
                        .rounded_full()
                        .w(px(width))
                        .h(px(3.))
                        .bg(rgb(if i == 0 { tint } else { 0x424451 })),
                )
            }
        }
    }
    card = card.gap_2().child(drawing.opacity(0.8)).child(
        div()
            .text_xs()
            .text_color(rgb(tint))
            .child(a.format.clone()),
    );
    card
}
impl Studio {
    fn center_width(&self, w: &Window) -> f32 {
        f32::from(w.viewport_size().width)
            - 16.
            - if self.left { 228. } else { 0. }
            - if self.right { 268. } else { 0. }
    }
    pub fn grid_columns(&self, w: &Window) -> usize {
        self.view.columns(self.center_width(w), self.zoom_step)
    }
    fn header(&self, w: &Window, cx: &Context<Self>) -> Div {
        let mut header = bar()
            .h(px(46.))
            .relative()
            .gap_0()
            .flex_shrink_0()
            .bg(rgb(SIDE))
            .child(
                div()
                    .id("caption-drag")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, |e, w, cx| {
                        if e.click_count == 2 {
                            w.zoom_window();
                        } else {
                            move_caption(w);
                        }
                        // WM_NCLBUTTONDOWN is also delivered to GPUI. Do not dispatch it twice.
                        cx.stop_propagation();
                        w.prevent_default();
                    }),
            );
        let title = bar()
            .pl_3()
            .flex_shrink_0()
            .when(self.left, |d| d.w(px(228.)))
            .child(icons::logo());
        header = header.child(title);
        for (id, glyph, label, forward, enabled) in [
            ("back", "nav-back", "后退", false, !self.nav_back.is_empty()),
            (
                "forward",
                "nav-forward",
                "前进",
                true,
                !self.nav_forward.is_empty(),
            ),
        ] {
            let nav = if enabled {
                button(id, "", cx, move |s, w, cx| s.navigate(forward, w, cx)).child(icon(glyph))
            } else {
                bar()
                    .id(id)
                    .h(px(30.))
                    .child(icon(glyph).text_color(rgb(0x595962)))
            };
            header = header.child(
                nav.occlude()
                    .w(px(32.))
                    .justify_center()
                    .tooltip(move |w, cx| {
                        gpui_component::tooltip::Tooltip::new(label).build(w, cx)
                    }),
            );
        }
        header = header.child(div().flex_1());
        if self.board.active.is_none() && !self.cg.open && !self.preview && !self.player.compare {
            if self.selection.ids.len() == 2
                && self
                    .library
                    .assets
                    .iter()
                    .filter(|a| self.selection.ids.contains(&a.id))
                    .all(|a| matches!(a.file_type.as_str(), "image" | "video"))
            {
                header = header.child(
                    action_button("compare", "双屏对比", cx, |s, _, _| {
                        s.leave();
                        s.player.compare = true;
                    })
                    .occlude(),
                );
            }
            let mut group = bar().gap_1().mr_2().min_w_0().child(
                bar()
                    .bg(rgb(0x16161a))
                    .border_1()
                    .border_color(rgba(0xffffff1a))
                    .rounded_md()
                    .px_2()
                    .occlude()
                    .w(px(315.))
                    .min_w(px(120.))
                    .child(icon("search"))
                    .child(
                        div()
                            .flex_1()
                            .child(Input::new(&self.input).appearance(false)),
                    )
                    .when(!self.query.is_empty(), |b| {
                        b.child(
                            button("clear", "", cx, |s, w, cx| {
                                s.input.update(cx, |i, cx| i.set_value("", w, cx))
                            })
                            .occlude()
                            .child(icon("close")),
                        )
                    }),
            );
            group = group.child(
                button("filters", "", cx, |s, _, _| s.filters.open ^= true)
                    .relative()
                    .occlude()
                    .child(icon("filter").when(self.filters.open, |i| i.text_color(rgb(BLUE))))
                    .when(self.filters.active(), |b| b.child(dot())),
            );

            let key = match self.view {
                ViewMode::LargeGrid => "grid",
                ViewMode::CompactGrid => "compact",
                ViewMode::List => "list",
            };
            header = header.child(
                group.child(
                    button("view", "", cx, |s, _, _| {
                        s.view = s.view.next_mode();
                        s.reveal = true;
                    })
                    .occlude()
                    .child(icon(key)),
                ),
            );
        }
        header
            .child(
                bar()
                    .gap_0()
                    .flex_shrink_0()
                    .when(self.right && self.cg.detail.is_none(), |v| {
                        v.w(px(if self.board.active.is_some() {
                            if self.board.workbench() {
                                316.
                            } else {
                                self.agent.width
                            }
                        } else {
                            268.
                        }))
                        .child(div().flex_1())
                    })
                    .child(
                        button("gear", "", cx, |s, w, cx| s.settings_tab(0, w, cx))
                            .occlude()
                            .relative()
                            .child(icon(controls::action_icon("打开设置")))
                            .when(self.update_available(), |b| b.child(dot())),
                    )
                    .child(caption("min", WindowControlArea::Min, "min"))
                    .child(caption(
                        "max",
                        WindowControlArea::Max,
                        if w.is_maximized() { "restore" } else { "max" },
                    ))
                    .child(caption("close", WindowControlArea::Close, "close")),
            )
            .when(cfg!(windows) && !w.is_maximized(), |h| {
                h.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(px(5.))
                        .occlude(),
                )
            })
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
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .opacity(if visible {
                self.grips[left as usize].1
            } else {
                self.grips[left as usize].1.max(0.45)
            })
            .on_hover(cx.listener(move |s, hover: &bool, _, _| s.grips[left as usize].0 = *hover))
            .cursor_pointer()
            .child(
                bar()
                    .w(px(10.))
                    .h(px(64.))
                    .bg(rgb(SIDE))
                    .border_1()
                    .border_color(line())
                    .when(left, |b| b.rounded_r_full().border_l_0())
                    .when(!left, |b| b.rounded_l_full().border_r_0())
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
        self.folder_nav(key, title, f, cx, None)
    }
    fn folder_tile(&self, title: &str, glyph: &str, tint: u32, count: usize) -> Div {
        let list = self.view == ViewMode::List;
        let big = self.view == ViewMode::LargeGrid;
        let tile = div()
            .flex()
            .p_1()
            .rounded_md()
            .size_full()
            .overflow_hidden()
            .cursor_pointer()
            .bg(rgb(CARD))
            .border_1()
            .border_color(line());
        let thumb = div()
            .rounded_md()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .child(
                icons::folder(glyph)
                    .size(px(if list { 24. } else { 54. }))
                    .text_color(rgb(tint)),
            );
        let name = div().flex_1().min_w_0().truncate().child(title.to_owned());
        let details = div()
            .text_xs()
            .text_color(rgb(DIM))
            .truncate()
            .child(format!("{count} 项"));
        let badge = bar()
            .flex_shrink_0()
            .px_2()
            .py(px(2.))
            .bg(line())
            .rounded_full()
            .text_xs()
            .child("文件夹");
        if list {
            tile.items_center()
                .py_0()
                .gap_2()
                .child(
                    thumb
                        .w(px(44.))
                        .h(px(32.))
                        .flex_shrink_0()
                        .bg(rgb(0x16161a)),
                )
                .child(name)
                .child(details.w(px(145.)))
                .child(badge)
                .child(div().w(px(78.)))
        } else {
            tile.flex_col()
                .gap_1()
                .child(
                    thumb
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .bg(rgb(0x18181d))
                        .border_t_2()
                        .border_color(rgb(tint)),
                )
                .child(bar().px_1().child(name).when(big, |b| b.child(badge)))
                .when(big, |d| d.child(details.px_1()))
        }
    }
    fn folder_nav(
        &self,
        key: &str,
        title: &str,
        f: Filter,
        cx: &Context<Self>,
        card: Option<(&str, u32)>,
    ) -> Stateful<Div> {
        let selected = self.filter == f && self.board.active.is_none() && !self.cg.open;
        let target = match &f {
            Filter::Loose => Some(String::new()),
            Filter::Folder(p) => Some(p.clone()),
            _ => None,
        };
        let label = title.to_string();
        let count = self.counts.get(key).copied().unwrap_or_default();
        let action = move |s: &mut Studio, _: &mut Window, _: &mut Context<Studio>| {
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
        };
        let id = SharedString::from(format!("nav:{}:{key}", card.is_some()));
        let nav = if let Some((glyph, tint)) = card {
            self.folder_tile(title, glyph, tint, count)
                .id(id)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .hover(|d| d.bg(rgb(0x292931)).border_color(rgb(0x525461)))
                .on_click(cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    w.focus(&s.focus);
                    action(s, w, cx);
                    cx.notify();
                }))
        } else {
            button(id, "", cx, action).flex_1().min_w_0()
        };
        let nav = nav.when_some(target, |d, path| {
            let dest = path.clone();
            let over = path.clone();
            d.drag_over::<ExternalPaths>(|style, _, _, _| style.bg(rgb(0x23536c)))
                .on_drag_move::<ExternalPaths>(cx.listener(
                    move |s, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                        if e.bounds.contains(&e.event.position) {
                            s.external = Some(over.clone());
                            cx.notify()
                        }
                    },
                ))
                .on_drop(cx.listener(move |s, paths: &ExternalPaths, w, cx| {
                    cx.stop_propagation();
                    s.external = None;
                    let files = s.route_fol_drop(paths.paths());
                    if files.is_empty() {
                        cx.notify();
                        return;
                    }
                    if s.board.active.is_some() {
                        if s.lightbox.is_none() && !s.board_modal_open() {
                            s.stage_board(Some(files), w);
                        }
                    } else {
                        s.import_to(&files, dest.clone());
                    }
                    cx.notify()
                }))
                .drag_over::<Originals>(|style, _, _, _| style.bg(rgb(0x30546b)))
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
        });
        if card.is_some() {
            return nav;
        }
        nav.when(selected, |d| d.bg(rgba(0x38bdf81c)).text_color(rgb(BLUE)))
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
                        .child(icons::folder(&node.icon).text_color(rgb(tint))),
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
                    .child(icons::folder(&node.icon).text_color(rgb(tint)));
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
    fn sidebar(&self, cx: &Context<Self>) -> Div {
        let mut side = stack()
            .id("sidebar")
            .w(px(228.))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(SIDE))
            .p_2()
            .gap_1()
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
                    s.edit(s.cg.query.clone(), w, cx);
                    if s.cg.empty() {
                        s.explore(cx)
                    }
                })
                .child(icon("cg").text_color(rgb(BLUE)))
                .child("CG 探索")
                .when(self.cg.open, |b| b.bg(rgba(0x38bdf81c)))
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
        vertical(
            stack().w(px(228.)).h_full().flex_shrink_0(),
            &self.bars.sidebar,
            side.child(div().my_2().h(px(1.)).bg(line()))
                .child(self.board_list(cx))
                .child(
                    bar()
                        .mt_2()
                        .pl_2()
                        .text_color(rgb(DIM))
                        .child(div().flex_1().child("文件夹"))
                        .child(
                            button("new", "", cx, |s, w, cx| s.folder_dialog("", false, w, cx))
                                .child(icon(controls::action_icon("新建文件夹"))),
                        ),
                )
                .children(self.folders(&self.library.folders, 0., cx))
                .child(div().flex_1().min_h(px(40.)))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|s, e: &MouseDownEvent, w, cx| {
                        s.menu("分类区", None, String::new(), e.position, w, cx)
                    }),
                ),
        )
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
            Some(Media::Fallback) => structure(a, false),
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
        let pinned = a.pinned;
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
            .bg(if a.pinned {
                rgba(0xfbbf2412)
            } else {
                rgb(CARD)
            })
            .border_1()
            .when(a.pinned && self.view == ViewMode::List, |d| d.border_l_2())
            .border_color(if selected {
                rgb(BLUE)
            } else if a.pinned {
                if self.view == ViewMode::List {
                    rgb(0xfbbf24)
                } else {
                    rgba(0xfbbf2488)
                }
            } else {
                line()
            })
            .hover(move |d| {
                d.bg(rgb(0x292931)).border_color(rgb(if selected {
                    BLUE
                } else if pinned {
                    0xfbbf24
                } else {
                    0x525461
                }))
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    s.selection.context(context.id.clone());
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
                s.single = false;
                s.preview = !multi && (!picture || s.selection.current.as_ref() == Some(&id));
                if e.modifiers().shift {
                    s.selection.range(
                        s.visible.iter().map(|n| s.library.assets[*n].id.clone()),
                        i,
                        e.modifiers().control,
                    )
                } else {
                    s.selection.select(id.clone(), multi)
                }
                s.confirm = None;
                cx.notify();
            }));
        let count = self.annotation_index.get(&a.id).map_or(0, Vec::len);
        let details = dimensions(&a);
        if self.view == ViewMode::List {
            let thumb = if picture || a.file_type == "video" || a.cover_path.is_some() {
                self.artwork(&a, false)
            } else {
                structure(&a, true)
            };
            tile = tile
                .items_center()
                .py_0()
                .gap_2()
                .child(
                    div()
                        .w(px(44.))
                        .h(px(32.))
                        .flex_shrink_0()
                        .rounded_md()
                        .overflow_hidden()
                        .bg(rgb(0x16161a))
                        .child(thumb),
                )
                .children(annotations::badge(count))
                .when(a.pinned, |d| d.child(pin_badge(true)))
                .child(div().flex_1().min_w_0().truncate().child(a.name.clone()))
                .child(
                    div()
                        .w(px(145.))
                        .truncate()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child(details),
                )
                .child(format_badge(&a))
                .child(
                    div()
                        .w(px(78.))
                        .text_right()
                        .text_xs()
                        .text_color(rgb(DIM))
                        .child(size_label(&a)),
                );
        } else {
            let big = self.view == ViewMode::LargeGrid;
            let thumb = if a.file_type == "video" {
                self.hover_video(a.clone(), cx)
            } else {
                self.artwork(&a, false)
            };
            tile = tile
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .overflow_hidden()
                        .rounded_md()
                        .bg(rgb(0x18181d))
                        .relative()
                        .child(thumb)
                        .children(annotations::badge(count).map(|d| d.absolute().left_1().top_1()))
                        .when(!a.tags.is_empty(), |d| {
                            let limit = if big { 3 } else { 2 };
                            let pill = || {
                                bar()
                                    .min_w_0()
                                    .px_1()
                                    .py_0p5()
                                    .rounded_full()
                                    .bg(rgba(0x121218cc))
                                    .border_1()
                                    .border_color(rgba(0xffffff1c))
                                    .text_size(px(if big { 11. } else { 10. }))
                                    .text_color(rgb(0xf1f5f9))
                            };
                            let tags = bar()
                                .absolute()
                                .left_1()
                                .right_1()
                                .bottom_1()
                                .gap_1()
                                .overflow_hidden()
                                .children(a.tags.iter().take(limit).map(|tag| {
                                    pill()
                                        .child(
                                            div()
                                                .size(px(5.))
                                                .flex_shrink_0()
                                                .rounded_full()
                                                .bg(rgb(self.tag_color(tag).1)),
                                        )
                                        .child(div().min_w_0().truncate().child(tag.clone()))
                                }))
                                .when(a.tags.len() > limit, |b| {
                                    b.child(
                                        pill()
                                            .flex_shrink_0()
                                            .child(format!("+{}", a.tags.len() - limit)),
                                    )
                                });
                            d.child(tags)
                        })
                        .when(a.pinned, |v| {
                            v.child(pin_badge(big).absolute().right_1().top_1())
                        }),
                )
                .child(
                    bar()
                        .px_1()
                        .when(a.pinned, |d| {
                            d.child(icon(controls::action_icon("置顶")).text_color(rgb(0xfbbf24)))
                        })
                        .child(div().flex_1().min_w_0().truncate().child(a.name.clone()))
                        .when(big, |b| b.child(format_badge(&a))),
                )
                .when(big, |d| {
                    d.child(
                        div()
                            .px_1()
                            .text_xs()
                            .text_color(rgb(DIM))
                            .truncate()
                            .child(if details.is_empty() {
                                size_label(&a)
                            } else {
                                details
                            }),
                    )
                });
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
                    "",
                    cx,
                    move |s, _, _| s.open_asset_default(&path),
                )
                .child(icon(controls::action_icon("在默认应用打开")))
                .child("打开")
                .bg(rgb(CARD))
                .text_color(rgb(BLUE)),
            )
            .child(
                button(
                    SharedString::from(format!("{area}-locate")),
                    "",
                    cx,
                    move |_, _, cx| cx.reveal_path(std::path::Path::new(&reveal)),
                )
                .child(icon(controls::action_icon("在资源管理器定位")))
                .child("定位")
                .bg(rgb(CARD)),
            )
    }
    fn center(
        &mut self,
        current: Option<&Arc<Asset>>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        self.sync_explore_player(cx);
        if self.player.compare {
            let mut items: Vec<_> = self
                .library
                .assets
                .iter()
                .filter(|a| self.selection.ids.contains(&a.id))
                .cloned()
                .collect();
            if items.len() == 2 {
                if self.player.first.as_ref() == Some(&items[1].id) {
                    items.reverse()
                }
                return self.cinema(items, cx);
            }
            self.player.compare = false;
        }
        if let Some(a) = current
            .filter(|a| self.preview && matches!(a.file_type.as_str(), "video" | "image" | "audio"))
        {
            return self.cinema(vec![a.clone()], cx);
        }
        if self.explore_video().is_none() {
            self.player.clear(cx);
        }
        if self.board.active.is_some() {
            return self.board_view(w, cx);
        }
        if self.cg.open {
            return self.discover_view(self.center_width(w), w.scale_factor(), cx);
        }
        let center = stack().flex_1().min_w_0().h_full().p_2();
        if let Some(a) = current.filter(|_| self.preview) {
            let context = a.clone();
            return center
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        s.menu(
                            "预览素材",
                            Some(context.clone()),
                            String::new(),
                            e.position,
                            w,
                            cx,
                        )
                    }),
                )
                .child(bar().child(div().flex_1().truncate().child(a.name.clone())))
                .child(if a.file_type == "doc" {
                    self.document(a, w, cx)
                } else {
                    if matches!(self.decoder.get(a, true), Some(Media::Fallback)) {
                        fallback(a, 0, cx).flex_1()
                    } else {
                        div().flex_1().min_h_0().child(self.artwork(a, true))
                    }
                });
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
                    } else {
                        s.begin_marquee(e, w);
                        cx.notify();
                    }
                }),
            );
        let folders: Vec<_> = self
            .browse_folders()
            .iter()
            .map(|f| {
                (
                    f.relative_path.clone(),
                    f.name.clone(),
                    f.icon.clone(),
                    f.color.clone(),
                )
            })
            .collect();
        if self.visible.is_empty() && folders.is_empty() {
            return center
                .items_center()
                .justify_center()
                .text_color(rgb(DIM))
                .child(if self.query.is_empty() && !self.filters.active() {
                    "拖入文件或文件夹"
                } else {
                    "没有匹配的素材"
                });
        }
        let cols = self.grid_columns(w);
        if self.reveal {
            if let Some(i) = self.current() {
                self.scroll.scroll_to_item(i / cols, ScrollStrategy::Center);
            }
            self.reveal = false;
        }
        let rows = (self.visible.len() + folders.len()).div_ceil(cols);
        let list = uniform_list(
            "assets",
            rows,
            cx.processor(move |s, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|r| {
                        let mut d = div().flex().w_full().h(px(s.view.height(s.zoom_step)));
                        for i in row(r, cols, s.visible.len() + folders.len()) {
                            let card = if i < s.visible.len() {
                                s.tile(i, cx).into_any_element()
                            } else {
                                let (path, name, glyph, color) = &folders[i - s.visible.len()];
                                let tint = u32::from_str_radix(color.trim_start_matches('#'), 16)
                                    .unwrap_or(BLUE);
                                let target = path.clone();
                                s.folder_nav(
                                    &format!("/{path}"),
                                    name,
                                    Filter::Folder(path.clone()),
                                    cx,
                                    Some((glyph, tint)),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                                        cx.stop_propagation();
                                        s.menu("文件夹", None, target.clone(), e.position, w, cx)
                                    }),
                                )
                                .relative()
                                .into_any_element()
                            };

                            d = d.child(
                                div()
                                    .w(relative(1. / cols as f32))
                                    .h_full()
                                    .p_1()
                                    .child(card),
                            );
                        }
                        d
                    })
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(self.scroll.clone())
        .size_full();
        center.child(
            overlay(fill(), &self.scroll, list)
                .child(board::measure(self.asset_region.clone()))
                .children(self.marquee_box()),
        )
    }
}
impl Render for Studio {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.board.active.is_none()
            || self.preview
            || self.popup.is_some()
            || self.settings.is_some()
            || self.confirm.is_some()
            || self.lightbox.is_some()
        {
            self.board.note_popup.dismiss();
        }
        if self.board.picking()
            && (!self.board.panel.is_empty()
                || self.popup.is_some()
                || self.settings.is_some()
                || self.confirm.is_some()
                || self.lightbox.is_some()
                || self.board.graph.expanded.is_some()
                || self.board.graph.compare.is_some()
                || !self.board.conflicts.is_empty())
        {
            self.board.cancel_canvas_pick();
            self.end_drag();
        }
        selectable::begin(cx);
        self.agent.restore_field(w, cx);
        self.prepare_prompt(w, cx);
        self.track_navigation();
        if !self.right || self.cg.detail.is_some() || self.board.active.is_some() {
            self.leave_details(cx)
        }
        let current = self.selected_asset();
        let inspected = current.clone().or_else(|| {
            if self.board.active.is_none() && self.single && self.selection.ids.len() > 1 {
                self.library
                    .assets
                    .iter()
                    .find(|a| self.selection.ids.contains(&a.id))
                    .cloned()
            } else {
                None
            }
        });
        self.sync_marks(inspected.as_ref());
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
        self.board.prune_strokes(w);
        if !cx.has_active_drag() {
            middle = middle
                .child(self.handle(true, cx))
                .when(self.cg.detail.is_none(), |d| {
                    d.child(self.handle(false, cx))
                });
        }
        body = body.child(middle);
        if self.right && self.cg.detail.is_none() {
            if self.board.active.is_none() {
                body = body.child(self.inspector(inspected.as_ref(), w, cx))
            } else if self.marks.board_item.is_some()
                && let Some(a) = current.as_ref()
            {
                let rows = self.mark_list(a, w, cx);
                body = body.child(
                    stack()
                        .w(px(self.agent.width))
                        .h_full()
                        .flex_shrink_0()
                        .bg(rgb(SIDE))
                        .border_l_1()
                        .border_color(line())
                        .child(
                            bar()
                                .p_2()
                                .child(div().flex_1().min_w_0().truncate().child(a.name.clone()))
                                .child(button("end-annotations", "完成", cx, |s, _, _| {
                                    s.marks.stop()
                                })),
                        )
                        .child(vertical(
                            fill(),
                            &self.bars.inspector,
                            stack().id("board-annotations").p_3().children(rows),
                        )),
                );
            } else if !self.board.workbench() {
                body = body.child(self.agent_panel(w, cx))
            }
        }
        self.decoder.scale_factor = w.scale_factor();
        self.decoder.cache_only = false;
        if !cx.has_active_drag() {
            self.external = None;
        }
        if let Some(target) = &self.external {
            body = body.relative().child(
                div()
                    .absolute()
                    .size_full()
                    .border_2()
                    .border_color(rgb(BLUE))
                    .flex()
                    .justify_center()
                    .items_end()
                    .pb_6()
                    .child(div().rounded_full().bg(rgb(0x225472)).px_4().py_2().child(
                        if self.board.active.is_some() {
                            "松手添加到画布 · 暂不入库".to_string()
                        } else {
                            format!(
                                "松手导入到 {}",
                                if target.is_empty() {
                                    "根目录"
                                } else {
                                    &target
                                }
                            )
                        },
                    )),
            );
        }
        let mut root = selectable::root(stack(), cx)
            .relative()
            .size_full()
            .bg(rgb(0x16161a))
            .text_color(rgb(0xe4e4ed))
            .text_size(px(13.))
            .track_focus(&self.focus)
            .on_modifiers_changed(cx.listener(|_, _, _, cx| cx.notify()))
            .capture_key_down(cx.listener(|s, e: &KeyDownEvent, w, cx| {
                if matches!(e.keystroke.key.as_str(), "escape" | "left" | "right") {
                    s.viewer.cancel();
                }
                if s.board.note_popup.escape(&e.keystroke.key)
                    || s.board.escape_arrange_menu(&e.keystroke.key)
                {
                    cx.stop_propagation();
                    w.prevent_default();
                    cx.notify();
                    return;
                }
                if s.board.picking() {
                    if s.board.escape_canvas_pick(&e.keystroke.key) {
                        s.end_drag();
                    } else if e.keystroke.key == "space" || s.keys.is_preview_key(&e.keystroke) {
                        s.board.space = true;
                    }
                    cx.stop_propagation();
                    w.prevent_default();
                    cx.notify();
                    return;
                }
                if selectable::key(e, cx) {
                    w.prevent_default();
                    return;
                }
                if s.batch.is_some() {
                    if e.keystroke.key == "escape" {
                        s.close_batch();
                        cx.notify()
                    }
                    cx.stop_propagation();
                    w.prevent_default();
                    return;
                }
                if s.confirm.is_some() {
                    if e.keystroke.key == "escape" {
                        s.confirm = None;
                        cx.notify()
                    }
                    cx.stop_propagation();
                    w.prevent_default();
                    return;
                }
                if s.board.graph.compare.is_some() {
                    if s.board.close_compare(&e.keystroke.key) {
                        w.focus(&s.focus);
                        cx.notify()
                    }
                    cx.stop_propagation();
                    w.prevent_default();
                    return;
                }
                if let Some(view) = s.lightbox.as_mut() {
                    if view.key(&e.keystroke.key) {
                        s.lightbox = None;
                    }
                    cx.stop_propagation();
                    w.prevent_default();
                    cx.notify();
                    return;
                }
                if ime::owns(&e.keystroke.key, ime::marked(w, cx)) {
                    cx.stop_propagation();
                    return;
                }
                if e.keystroke.key == "escape" && (s.details.renaming || s.details.expanded) {
                    cx.stop_propagation();
                    w.prevent_default();
                    if s.details.expanded {
                        s.toggle_notes(w, cx)
                    } else {
                        s.end_rename(false, cx);
                        w.focus(&s.focus)
                    }
                    return;
                }
                if s.details.expanded || s.details.renaming {
                    return;
                }
                if s.board.graph.expanded.is_some() {
                    if e.keystroke.key == "escape" {
                        s.close_prompt(w, cx);
                        cx.stop_propagation();
                        w.prevent_default();
                        cx.notify()
                    }
                    return;
                }
                if e.keystroke.key == "escape" {
                    s.finish_slider();
                }
                if e.keystroke.key == "escape" && s.agent.dismiss_options() {
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if e.keystroke.key == "escape"
                    && ((s.settings == Some(5) && s.ai.dismiss_dropdown())
                        || std::mem::take(&mut s.board.category_open))
                {
                    cx.stop_propagation();
                    w.prevent_default();
                    cx.notify();
                    return;
                }
                if e.keystroke.key == "escape" && s.board.graph.escape_menu() {
                    cx.stop_propagation();
                    w.prevent_default();
                    cx.notify();
                    return;
                }
                if !s.board.conflicts.is_empty() {
                    if e.keystroke.key == "escape" && !e.is_held {
                        s.resolve_conflict(None);
                        cx.notify();
                    }
                    cx.stop_propagation();
                    w.prevent_default();
                    return;
                }
                if s.board.panel == "参考图" && e.keystroke.key == "escape" {
                    s.board.panel = "";
                    w.focus(&s.focus);
                    cx.stop_propagation();
                    w.prevent_default();
                    cx.notify();
                    return;
                }
                if s.lightbox.is_some() || s.board_modal_open() {
                    match e.keystroke.key.as_str() {
                        "escape" => s.board.panel = "",
                        "enter" if !e.is_held => s.submit_board(cx),
                        _ => return,
                    }
                    if !s.board_modal_open() {
                        w.focus(&s.focus);
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                if s.settings == Some(1) && s.keys.record(e) {
                    cx.stop_propagation();
                    w.prevent_default();
                    cx.notify();
                    return;
                }
                let action = s.keys.action(&e.keystroke);
                if matches!(action, Some("back" | "forward"))
                    && s.settings.is_none()
                    && s.popup.is_none()
                    && s.folder_edit.is_none()
                    && (s.focus.is_focused(w)
                        || e.keystroke.modifiers.control
                        || e.keystroke.modifiers.alt)
                {
                    s.navigate(action == Some("forward"), w, cx);
                    cx.stop_propagation();
                } else if action == Some("update")
                    && !e.is_held
                    && s.folder_edit.is_none()
                    && (s.focus.is_focused(w)
                        || e.keystroke.modifiers.control
                        || e.keystroke.modifiers.alt)
                {
                    s.popup = None;
                    w.focus(&s.focus);
                    s.settings_tab(4, w, cx);
                    s.check_update();
                    cx.stop_propagation();
                    cx.notify();
                } else if e.keystroke.key == "escape" {
                    s.key(e, w, cx);
                    cx.stop_propagation()
                }
            }))
            .capture_key_up(cx.listener(|s, e: &KeyUpEvent, _, cx| {
                if s.board.space
                    && (e.keystroke.key == "space" || s.keys.is_preview_key(&e.keystroke))
                {
                    s.board.space = false;
                    cx.notify()
                }
            }))
            .on_key_down(cx.listener(Self::key))
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left) {
                    s.scrub_board(e.position.x, false, cx);
                    s.grade_motion(e.position, false, cx);
                    s.depth_motion(e.position, false, cx);
                    s.player.motion(e.position, false, cx)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, e: &MouseUpEvent, _, cx| {
                    s.scrub_board(e.position.x, true, cx);
                    s.player.motion(e.position, true, cx);
                    s.end_drag();
                    cx.notify()
                }),
            )
            .on_drag_move::<ExternalPaths>(cx.listener(|s, _, _, cx| {
                if s.board_modal_open() {
                    return;
                }
                let target = s.filter.target();
                if s.external.as_ref() != Some(&target) {
                    s.external = Some(target);
                    cx.notify()
                }
            }))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| {
                s.external = None;
                let files = s.route_fol_drop(paths.paths());
                if files.is_empty() {
                    cx.notify();
                    return;
                }
                if !s.board_modal_open() {
                    if s.board.active.is_some() {
                        s.stage_board(Some(files), w);
                    } else {
                        s.import(&files);
                    }
                }
                cx.notify();
            }))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::board_right))
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|s, _, _, cx| {
                    s.end_drag();
                    cx.notify()
                }),
            )
            .child({
                let motion = cx.listener(|s, e: &MouseMoveEvent, w, cx| {
                    // Occluding popups hide the root hitbox, so capture before bubbling.
                    if s.effort_drag.is_some() {
                        if e.pressed_button == Some(MouseButton::Left) {
                            if let Some(mut drag) = s.effort_drag.take() {
                                drag.update(e.position.x, s, w, cx);
                                s.effort_drag = Some(drag);
                            }
                        } else {
                            s.finish_slider();
                            cx.notify();
                        }
                        cx.stop_propagation();
                        return;
                    }
                    if s.marquee.is_some() {
                        if e.pressed_button != Some(MouseButton::Left) {
                            s.marquee = None;
                            cx.notify();
                        } else if s.update_marquee(e.position, false) {
                            cx.notify();
                        }
                        cx.stop_propagation();
                    }
                });
                let release = cx.listener(|s, e: &MouseUpEvent, w, cx| {
                    if e.button == MouseButton::Left
                        && let Some(mut drag) = s.effort_drag.take()
                    {
                        drag.update(e.position.x, s, w, cx);
                        drag.finish(s);
                        cx.stop_propagation();
                        cx.notify();
                        return;
                    }
                    if e.button == MouseButton::Left && s.marquee.is_some() {
                        s.finish_marquee(e.position);
                        cx.stop_propagation();
                        cx.notify();
                    }
                });
                canvas(
                    |_, _, _| (),
                    move |_, _, w, _| {
                        w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                            if phase.capture() {
                                motion(e, w, cx)
                            }
                        });
                        w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                            if phase.capture() {
                                release(e, w, cx)
                            }
                        });
                    },
                )
                .absolute()
                .size_0()
            })
            // Install before the overlay children, even before the first drag frame.
            .when(
                self.agent.resizing()
                    || (self.board.active.is_some()
                        && self.lightbox.is_none()
                        && self.board.graph.compare.is_none()
                        && self.board.graph.expanded.is_none()),
                |root| {
                    let motion = cx.listener(Self::capture_board_motion);
                    let release = cx.listener(Self::capture_board_release);
                    root.child(
                        canvas(
                            |_, _, _| (),
                            move |_, _, w, _| {
                                w.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                                    if phase.capture() {
                                        motion(e, w, cx)
                                    }
                                });
                                w.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                                    if phase.capture() {
                                        release(e, w, cx)
                                    }
                                });
                            },
                        )
                        .absolute()
                        .size_0(),
                    )
                },
            )
            .child(self.header(w, cx))
            .when(
                (self.filters.open || self.filters.color.is_some())
                    && self.board.active.is_none()
                    && !self.cg.open
                    && !self.preview
                    && !self.player.compare,
                |v| v.child(self.filter_bar(cx)),
            )
            .child(body);
        #[cfg(windows)]
        {
            root = root.on_drag_move::<Originals>(drag_out::native);
        }
        if let Some(change) = &self.folder_edit {
            root = root.child(self.folder_panel(change, cx));
        }
        if let Some(tab) = self.settings {
            root = root.child(self.settings_panel(tab, cx));
        }
        let popup = || {
            stack()
                .occlude()
                .absolute()
                .bottom_4()
                .right_4()
                .w(px(280.))
                .p_3()
                .rounded_lg()
                .bg(rgb(CARD))
                .border_1()
                .border_color(line())
                .shadow_lg()
        };
        if let Some(state) = &self.folio_export {
            let mut panel = popup()
                .when(self.status.is_some(), |v| v.bottom(px(128.)))
                .min_w_0()
                .overflow_hidden()
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
            let (label, detail) = match state {
                ExportState::Choosing => ("请选择保存位置", None),
                ExportState::Packing => ("正在打包画布原件…", None),
                ExportState::Saved(path, count) => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    let detail = if *count == 0 {
                        name.into_owned()
                    } else {
                        format!("{count} 项原件缺失 · {name}")
                    };
                    ("画布已导出", Some(detail))
                }
                ExportState::Failed(e) => ("导出画布失败", Some(e.clone())),
            };
            let mut title = bar().child(div().flex_1().child(label));
            if let ExportState::Saved(path, _) = state {
                let path = path.clone();
                title = title.child(button(
                    "folio-reveal",
                    "定位文件",
                    cx,
                    move |_, _, cx| cx.reveal_path(&path),
                ));
            }
            if let Some(detail) = detail {
                title = title.child(
                    button("folio-dismiss", "", cx, |s, _, _| s.folio_export = None)
                        .child(icon("close")),
                );
                panel = panel.child(title).child(div().text_sm().child(detail));
            } else {
                panel = panel.child(title);
            }
            root = root.child(panel);
        }
        if let Some((label, n, total)) = &self.status {
            let mut panel = popup().child(
                bar()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .truncate()
                            .child(label.clone()),
                    )
                    .child(
                        button("dismiss", "", cx, |s, _, _| s.status = None)
                            .occlude()
                            .child(icon("close")),
                    ),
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
        if let Some(notes) = &self.notes_expanded {
            root = root.child(
                board::mentions::editor_mask(cx, Studio::toggle_notes).child(
                    board::mentions::editor_card()
                        .child(board::mentions::note_frame(notes, true, cx)),
                ),
            );
        }
        if let Some((label, _)) = self.toast {
            let label = if label.is_empty() {
                self.toast_message.clone()
            } else {
                label.to_owned()
            };
            root = root.child(
                div()
                    .absolute()
                    .bottom_4()
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(
                        bar()
                            .rounded_full()
                            .px_4()
                            .py_2()
                            .shadow_lg()
                            .border_1()
                            .border_color(line())
                            .bg(rgb(CARD))
                            .child(label),
                    ),
            );
        }
        if let Some(m) = self.popup.clone() {
            root = root.child(self.context_menu(&m, w, cx));
        }
        if self.board_modal_open() {
            root = root.child(self.board_modal(cx));
        }
        if self.board.panel == "参考图" && self.board.active.is_some() {
            root = root.child(self.reference_picker(cx))
        }
        if self.board.graph.expanded.is_some() {
            root = root.child(self.prompt_overlay(cx))
        }
        if self.board.graph.compare.is_some() {
            root = root.child(self.compare_view(w, cx))
        }
        if self.lightbox.is_some() {
            root = root.child(self.lightbox_view(w, cx))
        } else if let Some(board) = &self.board.active
            && ((!self.ai.running.is_empty()
                && board.nodes.iter().any(|node| {
                    node.kind == folio_core::models::NodeKind::ImageGen
                        && self
                            .ai
                            .running
                            .get(&node.id)
                            .is_some_and(|job| !job.cancelled())
                }))
                || (self.right
                    && self.cg.detail.is_none()
                    && !self.board.workbench()
                    && self.agent.generating()))
        {
            w.request_animation_frame();
        }
        if self.batch.is_some() {
            root = root.child(self.batch_panel(w, cx));
        }
        if let Some(p) = &self.confirm {
            let permanent = p.mode == LocalDeleteMode::Permanent;
            let title = if p.boards > 0 {
                format!("该素材正在 {} 个画布中使用", p.boards)
            } else {
                "确认删除？".into()
            };
            let target = p.folder.as_ref().map_or_else(
                || format!("{} 个素材", p.ids.len()),
                |path| format!("文件夹「{path}」及全部内容"),
            );
            let mut actions =
                bar()
                    .justify_end()
                    .gap_2()
                    .child(button("cancel", "取消", cx, |s, _, _| s.confirm = None));
            actions = actions.child(
                button(
                    "remove",
                    if p.boards > 0 {
                        "同时从画布移除"
                    } else if permanent {
                        "永久删除"
                    } else {
                        "移至回收站"
                    },
                    cx,
                    |s, _, _| s.finish_delete(false),
                )
                .text_color(rgb(0xfda4af)),
            );
            if p.boards > 0 {
                actions = actions.child(primary(button(
                    "preserve",
                    "保留画布副本",
                    cx,
                    |s, _, _| s.finish_delete(true),
                )))
            }
            root = root.child(
                stack()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x000000a0))
                    .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .child(
                        stack()
                            .w(px(468.))
                            .bg(rgb(0x202026))
                            .rounded_xl()
                            .p_5()
                            .gap_3()
                            .shadow_lg()
                            .child(div().text_lg().child(title))
                            .child(
                                div()
                                    .text_sm()
                                    .whitespace_normal()
                                    .child(if permanent {
                                        format!("将永久删除{target}，此操作无法撤销。")
                                    } else {
                                        format!("将把{target}移至回收站。")
                                    })
                                    .when(permanent, |d| d.text_color(rgb(0xfda4af))),
                            )
                            .when(p.boards > 0, |d| {
                                d.child(heading(
                                    "保留副本会将画布中的素材转为未入库状态，并保留编辑与连线。",
                                ))
                            })
                            .child(actions),
                    ),
            )
        }
        if let Some(d) = self.viewer.overlay(w) {
            root = root.child(d)
        }
        ime::guard(root, cx)
    }
}

use gpui_component::scroll::{Scrollbar, ScrollbarHandle, ScrollbarShow};
#[derive(Default)]
pub(crate) struct Scrolls {
    pub sidebar: ScrollHandle,
    pub inspector: ScrollHandle,
    pub settings: ScrollHandle,
    pub folder: ScrollHandle,
    pub menu: ScrollHandle,
    pub peers: UniformListScrollHandle,
    pub sites: ScrollHandle,
    pub themes: ScrollHandle,
    pub categories: ScrollHandle,
    pub detail: ScrollHandle,
    pub notes: ScrollHandle,
    pub grade: ScrollHandle,
    pub depth: ScrollHandle,
    pub picker: UniformListScrollHandle,
    pub creation: ScrollHandle,
    pub prompt: ScrollHandle,
    pub providers: ScrollHandle,
    pub nodes: std::cell::RefCell<HashMap<String, NodeScrolls>>,
}
#[derive(Default)]
pub(crate) struct NodeScrolls {
    pub result: ScrollHandle,
    pub text: ScrollHandle,
    pub images: ScrollHandle,
}
#[track_caller]
pub(crate) fn horizontal(frame: Div, h: &ScrollHandle, view: Stateful<Div>) -> Div {
    frame
        .relative()
        .pb(px(8.))
        .child(view.track_scroll(h).overflow_x_scroll())
        .child(
            div().absolute().inset_0().overflow_hidden().child(
                div()
                    .absolute()
                    .top(px(5.))
                    .size_full()
                    .child(Scrollbar::horizontal(h).scrollbar_show(ScrollbarShow::Scrolling)),
            ),
        )
}
pub(crate) fn fill() -> Div {
    stack().flex_1().min_h_0().min_w_0()
}
/// Scrollbar uses absolute positioning. Only the viewport contributes to layout.
#[track_caller]
pub(crate) fn overlay(
    frame: Div,
    h: &(impl ScrollbarHandle + Clone),
    view: impl IntoElement,
) -> Div {
    frame
        .relative()
        .overflow_hidden()
        .min_h_0()
        .min_w_0()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(view)
        .child(
            div().absolute().inset_0().overflow_hidden().child(
                div()
                    .absolute()
                    .left(px(5.))
                    .size_full()
                    .child(Scrollbar::vertical(h).scrollbar_show(ScrollbarShow::Scrolling)),
            ),
        )
}
#[track_caller]
pub(crate) fn vertical(frame: Div, h: &ScrollHandle, view: Stateful<Div>) -> Div {
    overlay(
        frame,
        h,
        view.w_full().min_w_0().track_scroll(h).overflow_y_scroll(),
    )
}

#[core::prelude::v1::test]
fn overlay_preserves_independent_offsets() {
    let bars = Scrolls::default();
    let offset = point(px(0.), px(-42.));
    bars.settings.set_offset(offset);
    for _ in 0..2 {
        let _ = vertical(fill(), &bars.settings, stack().id("settings"));
        let _ = overlay(fill(), &bars.peers, div());
        assert_eq!(bars.settings.offset(), offset);
        assert_eq!(bars.menu.offset(), Point::default());
    }
}

/// Anchor in the row, but paint outside its scrolling viewport and above following fields.
pub(crate) fn floating_list(
    width: f32,
    height: f32,
    handle: &ScrollHandle,
    list: Stateful<Div>,
    cx: &Context<Studio>,
    close: impl Fn(&mut Studio) + 'static,
) -> Div {
    floating_list_except(width, height, handle, list, cx, [], close)
}

pub(crate) fn floating_list_except<const N: usize>(
    width: f32,
    height: f32,
    handle: &ScrollHandle,
    list: Stateful<Div>,
    cx: &Context<Studio>,
    keep_open: [board::Region; N],
    close: impl Fn(&mut Studio) + 'static,
) -> Div {
    div().absolute().top(relative(1.)).right_0().size_0().child(
        deferred(
            anchored()
                .anchor(Corner::TopRight)
                .snap_to_window_with_margin(px(6.))
                .child(
                    stack()
                        .mt_1()
                        .w(px(width))
                        .p_1()
                        .rounded_lg()
                        .bg(rgb(0x22242c))
                        .shadow_lg()
                        .border_1()
                        .border_color(rgba(0xffffff20))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .overflow_hidden()
                        .min_h_0()
                        .min_w_0()
                        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                        .id("floating-list-frame")
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .on_mouse_down_out(cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                            if keep_open.iter().any(|r| r.get().contains(&e.position)) {
                                return;
                            }
                            close(s);
                            cx.notify()
                        }))
                        .child(vertical(stack().h(px(height)), handle, list)),
                ),
        )
        .with_priority(2),
    )
}

pub(crate) fn anim_seconds() -> f32 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_secs_f32()
}

pub(crate) fn effort_label(level: &str) -> &'static str {
    match level {
        "off" | "none" => "关",
        "minimal" => "极简",
        "low" => "低",
        "medium" => "中",
        "high" => "高",
        "xhigh" => "极高",
        _ => "默认",
    }
}
pub(crate) fn effort_en(level: &str) -> &'static str {
    match level {
        "off" | "none" => "Off",
        "minimal" => "Minimal",
        "low" => "Low",
        "medium" => "Medium",
        "high" => "High",
        "xhigh" => "XHigh",
        "max" => "Max",
        _ => "Auto",
    }
}

const NEBULA_TRACK_H: f32 = 28.;
const NEBULA_PAD: f32 = 2.;
const NEBULA_THUMB_R: f32 = (NEBULA_TRACK_H - 2. * NEBULA_PAD) * 0.5;

fn nebula_thumb_center(width: f32, ratio: f32) -> (f32, f32) {
    let min_cx = NEBULA_PAD + NEBULA_THUMB_R;
    let max_cx = (width - NEBULA_PAD - NEBULA_THUMB_R).max(min_cx);
    let cx = min_cx + ratio.clamp(0., 1.) * (max_cx - min_cx);
    let fill_w = (cx + NEBULA_THUMB_R + NEBULA_PAD).min(width);
    (cx, fill_w)
}

fn effort_index(ratio: f32, count: usize) -> usize {
    (ratio.clamp(0., 1.) * count.saturating_sub(1) as f32).round() as usize
}

pub(crate) type ApplySlider =
    std::rc::Rc<dyn Fn(&mut Studio, String, &mut Window, &mut Context<Studio>)>;

fn magnetic_ratio(raw: f32, count: usize) -> f32 {
    if count <= 1 {
        return 0.;
    }
    let last = (count - 1) as f32;
    let raw = raw.clamp(0., 1.);
    let stop = (raw * last).round() / last;
    let distance = (raw - stop) * last;
    // A periodic sine detent keeps the slope positive even at the strongest catch.
    let tau = std::f32::consts::TAU;
    raw - 0.8 * (distance * tau).sin() / (tau * last)
}

pub(crate) type Sliders = HashMap<&'static str, SliderAnim>;

pub(crate) struct SliderAnim {
    from: f32,
    to: f32,
    start: std::time::Instant,
    held: bool,
}
impl SliderAnim {
    const DURATION: f32 = 0.14;

    fn settle(&mut self, target: f32) {
        // A click already started easing toward this stop on mouse down.
        if self.to != target {
            self.from = self.ratio();
            self.to = target;
            self.start = std::time::Instant::now();
        }
        self.held = false;
    }
    fn sample(&self, seconds: f32) -> f32 {
        let t = (seconds / Self::DURATION).clamp(0., 1.);
        if t == 1. {
            return self.to;
        }
        self.from + (self.to - self.from) * (1. - (1. - t).powi(3))
    }
    fn ratio(&self) -> f32 {
        self.sample(self.start.elapsed().as_secs_f32())
    }
    pub(crate) fn running(&self) -> bool {
        self.held || self.start.elapsed().as_secs_f32() < Self::DURATION
    }
}

impl Studio {
    pub(crate) fn finish_slider(&mut self) {
        if let Some(drag) = self.effort_drag.take() {
            drag.finish(self);
        }
    }
}

pub(crate) struct EffortDrag {
    press: Pixels,
    pickup_offset: Option<f32>,
    key: &'static str,
    bounds: Bounds<Pixels>,
    levels: Vec<String>,
    active: usize,
    apply: ApplySlider,
}
impl EffortDrag {
    fn finish(self, s: &mut Studio) {
        if let Some(anim) = s.ai.sliders.get_mut(self.key) {
            anim.settle(self.active as f32 / (self.levels.len() - 1) as f32);
        }
    }
    fn track(&mut self, x: Pixels, anim: &mut SliderAnim) -> usize {
        let width = f32::from(self.bounds.size.width);
        let inset = NEBULA_PAD + NEBULA_THUMB_R;
        let span = width - 2. * inset;
        if span <= 0. {
            return self.active;
        }
        let raw = |x: Pixels| (f32::from(x - self.bounds.origin.x) - inset) / span;
        let ratio = raw(x);
        let count = self.levels.len();
        let index = effort_index(ratio, count);
        let on_thumb = (raw(self.press) - anim.from).abs() * span <= NEBULA_THUMB_R;
        let threshold = if on_thumb { 0. } else { 2. };
        if self.pickup_offset.is_none() && f32::from(x - self.press).abs() > threshold {
            // Fade the gap from a track click without delaying motion on the thumb.
            self.pickup_offset = Some(anim.ratio() - magnetic_ratio(raw(self.press), count));
            anim.start = std::time::Instant::now();
        }
        if let Some(offset) = self.pickup_offset {
            anim.to = magnetic_ratio(ratio, count);
            anim.from = if ratio <= 0. || ratio >= 1. {
                anim.to
            } else {
                (anim.to + offset).clamp(0., 1.)
            };
        } else {
            anim.to = index as f32 / (count - 1) as f32;
        }
        index
    }

    fn update(&mut self, x: Pixels, s: &mut Studio, w: &mut Window, cx: &mut Context<Studio>) {
        let Some(anim) = s.ai.sliders.get_mut(self.key) else {
            return;
        };
        let index = self.track(x, anim);
        cx.notify();
        if index != self.active {
            self.active = index;
            (self.apply)(s, self.levels[index].clone(), w, cx);
        }
    }
}

pub(crate) fn nebula_slider(
    key: &'static str,
    sliders: &Sliders,
    heading: &'static str,
    readout: String,
    levels: Vec<String>,
    tick_labels: Vec<&'static str>,
    value: &str,
    cx: &Context<Studio>,
    apply: ApplySlider,
) -> Div {
    if levels.len() < 2 {
        return div();
    }
    let active = levels.iter().position(|v| v == value).unwrap_or(0);
    let count = levels.len();
    let last = (count - 1) as f32;
    let ratio = sliders.get(key).map_or(active as f32 / last, SliderAnim::ratio);
    let region = board::Region::default();
    let paint_region = region.clone();
    let secs = anim_seconds();

    let track = div()
        .relative()
        .w_full()
        .h(px(NEBULA_TRACK_H))
        .rounded_full()
        .overflow_hidden()
        .bg(rgb(0x1b1d27))
        .border_1()
        .border_color(rgba(0xffffff16))
        .child(board::measure(region.clone()))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    paint_region.set(bounds);
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if w < NEBULA_TRACK_H || h < 8. {
                        return;
                    }
                    let ox = f32::from(bounds.origin.x);
                    let oy = f32::from(bounds.origin.y);
                    let (thumb_cx, fill_w) = nebula_thumb_center(w, ratio);
                    let pill_r = px(h * 0.5);

                    // Flowing purple-indigo nebula gradient inside the filled left pill.
                    let shift = 0.5 + 0.5 * (secs * 1.15).sin();
                    let flow_left = rgba(0x3a3fa8ff);
                    let flow_mid = if shift > 0.5 {
                        rgba(0x7c4dff6b)
                    } else {
                        rgba(0x6d3ef66b)
                    };
                    let flow_right = rgba(0xc084fcff);
                    let fill_bounds = Bounds::new(
                        point(px(ox), px(oy)),
                        size(px(fill_w.max(h)), px(h)),
                    );
                    window.paint_quad(quad(
                        fill_bounds,
                        Corners::all(pill_r),
                        linear_gradient(
                            90.,
                            linear_color_stop(flow_left, 0.),
                            linear_color_stop(flow_right, 1.),
                        ),
                        Edges::default(),
                        rgba(0x00000000),
                        BorderStyle::Solid,
                    ));

                    // Secondary drifting luminous violet cloud band inside the filled pill.
                    let cloud_span = (fill_w * 0.55).max(h * 1.2);
                    let travel = (fill_w + cloud_span).max(1.);
                    let cloud_x = ((secs * 34.) % travel) - cloud_span;
                    let c_left = cloud_x.max(0.);
                    let c_right = (cloud_x + cloud_span).min(fill_w);
                    if c_right - c_left > 2. {
                        let cloud_bounds = Bounds::new(
                            point(px(ox + c_left), px(oy)),
                            size(px(c_right - c_left), px(h)),
                        );
                        window.paint_quad(quad(
                            cloud_bounds,
                            Corners::all(pill_r),
                            linear_gradient(
                                90.,
                                linear_color_stop(rgba(0x7c4dff00), 0.),
                                linear_color_stop(flow_mid, 0.5),
                            ),
                            Edges::default(),
                            rgba(0x00000000),
                            BorderStyle::Solid,
                        ));
                    }

                    // Always-on drifting & twinkling star particles in the purple nebula left of thumb.
                    let star_max_x = (thumb_cx - NEBULA_THUMB_R - 2.).max(0.);
                    if star_max_x > 8. {
                        const STARS: [(f32, f32, f32, f32, f32, bool); 16] = [
                            (0.06, 0.28, 1.35, 0.055, 0.4, true),
                            (0.14, 0.70, 1.05, 0.042, 1.8, false),
                            (0.21, 0.36, 1.55, 0.068, 3.1, true),
                            (0.29, 0.66, 1.15, 0.050, 4.4, false),
                            (0.36, 0.26, 1.25, 0.062, 0.9, true),
                            (0.43, 0.74, 1.45, 0.045, 2.5, true),
                            (0.51, 0.40, 1.10, 0.072, 5.2, false),
                            (0.58, 0.68, 1.50, 0.052, 1.2, true),
                            (0.65, 0.30, 1.20, 0.064, 3.8, false),
                            (0.72, 0.58, 1.35, 0.048, 0.2, true),
                            (0.79, 0.32, 1.10, 0.075, 2.9, false),
                            (0.86, 0.72, 1.45, 0.056, 4.7, true),
                            (0.92, 0.44, 1.25, 0.060, 1.6, true),
                            (0.18, 0.52, 0.95, 0.080, 5.8, false),
                            (0.47, 0.24, 1.00, 0.066, 2.1, false),
                            (0.75, 0.76, 1.05, 0.058, 3.5, true),
                        ];
                        for (sx, sy, rad, speed, phase, bright) in STARS {
                            let u = (sx + secs * speed).rem_euclid(1.0);
                            let px_x = 5. + u * (star_max_x - 5.).max(1.);
                            let px_y = 4. + sy * (h - 8.).max(1.);
                            let twinkle = 0.38 + 0.62 * (0.5 + 0.5 * (secs * 2.8 + phase).sin());
                            let alpha = (twinkle * if bright { 235. } else { 175. }) as u32;
                            let rgb_hex = if bright { 0xffffff00 } else { 0xe9d5ff00 };
                            let d = rad * 2.;
                            window.paint_quad(quad(
                                Bounds::new(
                                    point(px(ox + px_x - rad), px(oy + px_y - rad)),
                                    size(px(d), px(d)),
                                ),
                                Corners::all(px(rad)),
                                rgba(rgb_hex | alpha),
                                Edges::default(),
                                rgba(0x00000000),
                                BorderStyle::Solid,
                            ));
                        }
                    }

                    // Discrete stop dots along the track (excluding the active stop under the thumb).
                    for j in 0..count {
                        if j == active {
                            continue;
                        }
                        let (dot_cx, _) = nebula_thumb_center(w, j as f32 / last);
                        let dot_r = 2.0_f32;
                        let dot_col = if j < active {
                            rgba(0xffffff75)
                        } else {
                            rgba(0xffffff38)
                        };
                        window.paint_quad(quad(
                            Bounds::new(
                                point(px(ox + dot_cx - dot_r), px(oy + h * 0.5 - dot_r)),
                                size(px(dot_r * 2.), px(dot_r * 2.)),
                            ),
                            Corners::all(px(dot_r)),
                            dot_col,
                            Edges::default(),
                            rgba(0x00000000),
                            BorderStyle::Solid,
                        ));
                    }

                    // Pure white circular thumb flush to ends at index 0 and index last.
                    let thumb_d = NEBULA_THUMB_R * 2.;
                    let thumb_x = ox + thumb_cx - NEBULA_THUMB_R;
                    let thumb_y = oy + (h - thumb_d) * 0.5;
                    // Subtle dark shadow ring behind white thumb.
                    window.paint_quad(quad(
                        Bounds::new(
                            point(px(thumb_x - 1.), px(thumb_y + 0.5)),
                            size(px(thumb_d + 2.), px(thumb_d + 2.)),
                        ),
                        Corners::all(px(NEBULA_THUMB_R + 1.)),
                        rgba(0x00000044),
                        Edges::default(),
                        rgba(0x00000000),
                        BorderStyle::Solid,
                    ));
                    window.paint_quad(quad(
                        Bounds::new(point(px(thumb_x), px(thumb_y)), size(px(thumb_d), px(thumb_d))),
                        Corners::all(px(NEBULA_THUMB_R)),
                        rgb(0xffffff),
                        Edges::default(),
                        rgba(0x00000000),
                        BorderStyle::Solid,
                    ));
                },
            )
            .size_full(),
        );

    let mut ticks = bar().w_full().justify_between().px_1().mt_1();
    for (j, lbl) in tick_labels.into_iter().enumerate() {
        ticks = ticks.child(
            div()
                .text_size(px(11.))
                .text_color(if j == active {
                    rgb(0xa5b4fc)
                } else {
                    rgba(0xffffff66)
                })
                .when(j == active, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(lbl),
        );
    }

    stack()
        .w_full()
        .min_w_0()
        .flex_shrink_0()
        .gap_1p5()
        .child(
            bar()
                .text_xs()
                .child(
                    div()
                        .text_color(rgba(0xf4f6fcd8))
                        .font_weight(FontWeight::MEDIUM)
                        .child(heading),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_color(rgb(0x858eff))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(readout),
                ),
        )
        .child(
            stack()
                .w_full()
                .cursor_pointer()
                .child(track)
                .child(ticks)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        w.prevent_default();
                        s.finish_slider();
                        s.ai.sliders.insert(
                            key,
                            SliderAnim {
                                from: ratio,
                                to: ratio,
                                start: std::time::Instant::now(),
                                held: true,
                            },
                        );
                        let mut drag = EffortDrag {
                            press: e.position.x,
                            pickup_offset: None,
                            key,
                            bounds: region.get(),
                            levels: levels.clone(),
                            active,
                            apply: apply.clone(),
                        };
                        drag.update(e.position.x, s, w, cx);
                        s.effort_drag = Some(drag);
                    }),
                ),
        )
}

pub(crate) fn reasoning_slider(
    key: &'static str,
    sliders: &Sliders,
    levels: Vec<String>,
    value: &str,
    cx: &Context<Studio>,
    apply: fn(&mut Studio, String, &mut Window, &mut Context<Studio>),
) -> Div {
    if levels.len() < 2 {
        return div();
    }
    let active = levels.iter().position(|v| v == value).unwrap_or(0);
    let current = &levels[active];
    let readout = if current.is_empty() {
        "默认 · Auto".into()
    } else {
        format!("{} · {}", effort_label(current), effort_en(current))
    };
    let tick_labels: Vec<&'static str> = levels.iter().map(|l| effort_label(l)).collect();
    nebula_slider(
        key,
        sliders,
        "推理等级",
        readout,
        levels,
        tick_labels,
        value,
        cx,
        std::rc::Rc::new(apply),
    )
}
#[core::prelude::v1::test]
fn reasoning_stops() {
    for (x, index) in [
        (-1., 0),
        (0.124, 0),
        (0.125, 1),
        (0.5, 2),
        (0.874, 3),
        (0.875, 4),
        (1.5, 4),
    ] {
        assert_eq!(effort_index(x, 5), index);
    }
    assert_eq!(effort_index(0.5, 6), 3);
    assert_eq!(effort_index(0.9, 1), 0);
    // Thumb reaches flush left cap at 0.0 and flush right cap at 1.0.
    let (left_cx, left_fill) = nebula_thumb_center(240., 0.);
    assert_eq!(left_cx - NEBULA_THUMB_R, NEBULA_PAD);
    assert_eq!(left_fill, NEBULA_TRACK_H);
    let (right_cx, right_fill) = nebula_thumb_center(240., 1.);
    assert_eq!(right_cx + NEBULA_THUMB_R, 240. - NEBULA_PAD);
    assert_eq!(right_fill, 240.);
}

#[core::prelude::v1::test]
fn magnetic_detents() {
    for count in [0, 1] {
        assert_eq!(magnetic_ratio(0.8, count), 0.);
    }
    for count in 2..=12 {
        assert_eq!(magnetic_ratio(-1., count), 0.);
        assert_eq!(magnetic_ratio(2., count), 1.);
        let last = (count - 1) as f32;
        for i in 0..count {
            let stop = i as f32 / last;
            assert_eq!(magnetic_ratio(stop, count), stop);
            for delta in [-0.15, 0.15] {
                let raw = stop + delta / last;
                if (0.0..=1.0).contains(&raw) {
                    assert!((magnetic_ratio(raw, count) - stop).abs() < (raw - stop).abs());
                }
            }
        }
        let mut prev = 0.;
        for i in 0..=10000 {
            let next = magnetic_ratio(i as f32 / 10000., count);
            assert!(next >= prev);
            prev = next;
        }
    }
}

#[core::prelude::v1::test]
fn slider_settles_at_stop() {
    let mut anim = SliderAnim {
        from: 0.1,
        to: 0.41,
        start: std::time::Instant::now() - Duration::from_secs(1),
        held: true,
    };
    anim.settle(0.5);
    assert!(!anim.held);
    assert_eq!(anim.from, 0.41);
    assert_eq!(anim.to, 0.5);
    assert_eq!(anim.sample(0.), anim.from);
    let mut prev = anim.from;
    for ms in (10..140).step_by(10) {
        let next = anim.sample(ms as f32 / 1000.);
        assert!(next > prev && next < anim.to && next - prev < 0.02);
        prev = next;
    }
    assert_eq!(anim.sample(0.14), anim.to);
    assert_eq!(anim.sample(1.), anim.to);
}

#[cfg(test)]
fn slider_gesture(press: f32) -> (EffortDrag, SliderAnim) {
    // Five stops at x = 14, 64, 114, 164, 214.
    let anim = SliderAnim {
        from: 0.25,
        to: 0.25,
        start: std::time::Instant::now(),
        held: true,
    };
    let drag = EffortDrag {
        press: px(press),
        pickup_offset: None,
        key: "test",
        bounds: Bounds::new(point(px(0.), px(0.)), size(px(228.), px(28.))),
        levels: (0..5).map(|i| i.to_string()).collect(),
        active: 1,
        apply: std::rc::Rc::new(|_, _, _, _| unreachable!()),
    };
    (drag, anim)
}

#[core::prelude::v1::test]
fn slider_press_drag_and_release() {
    let (mut drag, mut anim) = slider_gesture(64.);
    assert_eq!(drag.track(drag.press, &mut anim), 1);
    assert_eq!(drag.track(px(65.), &mut anim), 1);
    assert_eq!(drag.pickup_offset, Some(0.));
    assert!(anim.ratio() > 0.25 && anim.ratio() < 0.255);
    let mut previous = anim.ratio();
    for x in 66..=152 {
        let index = drag.track(px(x as f32), &mut anim);
        let expected = match x {
            ..=88 => 1,
            89..=138 => 2,
            _ => 3,
        };
        assert_eq!(index, expected);
        assert!(anim.ratio() > previous && anim.ratio() - previous < 0.01);
        previous = anim.ratio();
    }
    assert!(previous > 0.69 && previous < 0.75);
    anim.settle(0.75);
    assert_eq!(anim.sample(0.), previous);
    assert_eq!(anim.sample(0.14), 0.75);
    assert!(!anim.held);
}

#[core::prelude::v1::test]
fn slider_pickup_preserves_grab_offset_and_clamps_edges() {
    let (mut drag, mut anim) = slider_gesture(69.);
    drag.track(drag.press, &mut anim);
    drag.track(px(70.), &mut anim);
    let offset = 0.25 - magnetic_ratio(0.275, 5);
    assert_eq!(drag.pickup_offset, Some(offset));
    assert_eq!(anim.sample(0.), magnetic_ratio(0.28, 5) + offset);
    assert_eq!(drag.track(px(240.), &mut anim), 4);
    assert_eq!(anim.ratio(), 1.);
    assert_eq!(drag.track(px(-10.), &mut anim), 0);
    assert_eq!(anim.ratio(), 0.);
}

#[core::prelude::v1::test]
fn slider_click_keeps_easing_through_release() {
    let (mut drag, mut anim) = slider_gesture(214.);
    let start = anim.start;
    assert_eq!(drag.track(drag.press, &mut anim), 4);
    anim.settle(1.);
    assert_eq!(anim.start, start);
    assert_eq!(anim.sample(0.), 0.25);
    assert!(anim.sample(0.07) > 0.25 && anim.sample(0.07) < 1.);
    assert_eq!(anim.sample(0.14), 1.);
}
