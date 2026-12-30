use super::*;
use gpui_component::input::{Enter, Escape, IndentInline, MoveDown, MoveUp, Position};

#[derive(Default)]
pub(super) struct Menu {
    pub(super) focused: bool,
    active: Option<usize>,
    scroll: ScrollHandle,
}
fn triggered(text: &str, cursor: usize) -> bool {
    text.get(..cursor).is_some_and(|s| s.ends_with('@'))
}
impl Menu {
    pub(super) fn update(&mut self, f: &InputState) {
        self.active = triggered(&f.value(), f.cursor()).then_some(0);
        self.scroll = Default::default()
    }
    pub(super) fn close(&mut self) {
        self.active = None
    }
    fn step(&mut self, len: usize, up: bool) {
        if len == 0 {
            return self.close();
        }
        let j = (self.active.unwrap_or(0) + if up { len - 1 } else { 1 }) % len;
        self.active = Some(j);
        self.scroll
            .set_offset(point(px(0.), px(-36. * j.saturating_sub(2) as f32)));
    }
}
pub(super) fn badge(j: usize) -> Div {
    div()
        .absolute()
        .bottom_0()
        .left_0()
        .px_1()
        .rounded_md()
        .bg(rgba(0x101218e0))
        .text_color(rgb(0xbae6fd))
        .text_size(px(10.))
        .line_height(px(13.))
        .child(format!("图{}", j + 1))
}
pub(super) fn insert(
    field: &Entity<InputState>,
    j: usize,
    end: bool,
    w: &mut Window,
    cx: &mut Context<Studio>,
) {
    field.update(cx, |f, cx| {
        if end {
            f.set_cursor_position(
                {
                    let text = f.value();
                    Position::new(
                        text.matches('\n').count() as u32,
                        text.rsplit('\n')
                            .next()
                            .unwrap_or_default()
                            .encode_utf16()
                            .count() as u32,
                    )
                },
                w,
                cx,
            )
        }
        let prefix = if triggered(&f.value(), f.cursor()) {
            ""
        } else {
            "@"
        };
        f.insert(format!("{prefix}图{} ", j + 1), w, cx);
        f.focus(w, cx)
    });
    cx.notify()
}
pub(super) fn tile(
    id: Option<String>,
    j: usize,
    a: &Arc<Asset>,
    decoder: &mut Decoder,
    cx: &Context<Studio>,
) -> Stateful<Div> {
    let pic = decoder.get(a, false);
    preview(j, a, pic).cursor_pointer().on_mouse_down(
        MouseButton::Left,
        cx.listener(move |s, _, w, cx| {
            cx.stop_propagation();
            w.prevent_default();
            if let Some(id) = &id {
                s.insert_node_ref(id.clone(), j, w, cx)
            } else {
                s.insert_agent_ref(j, w, cx)
            }
        }),
    )
}
pub(super) fn wrap(
    inner: Div,
    menu: &Menu,
    node: bool,
    assets: &[Arc<Asset>],
    decoder: &mut Decoder,
    cx: &Context<Studio>,
) -> Div {
    let len = assets.len();
    let Some(current) = menu.active.filter(|_| len > 0) else {
        return inner;
    };
    let current = current.min(len - 1);
    let mut rows = stack()
        .id(if node {
            "node-mentions"
        } else {
            "agent-mentions"
        })
        .size_full()
        .pr_3();
    for (j, a) in assets.iter().enumerate() {
        rows = rows.child(
            bar()
                .id(("mention", j))
                .cursor_pointer()
                .rounded_md()
                .px_1()
                .h(px(36.))
                .flex_shrink_0()
                .when(j == current, |v| v.bg(rgb(0x284464)))
                .hover(|v| v.bg(rgb(0x364357)))
                .child(div().size(px(30.)).child(agent::picture(decoder, a)))
                .child(
                    div()
                        .text_color(rgb(0x7dd3fc))
                        .child(format!("@图{}", j + 1)),
                )
                .child(div().flex_1().min_w_0().truncate().child(a.name.clone()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        s.choose_mention(node, j, w, cx)
                    }),
                ),
        )
    }
    let popup = ui::inset()
        .absolute()
        .bottom_full()
        .p_2()
        .gap_1()
        .bg(rgb(0x18181d))
        .occlude()
        .child(ui::heading("@参考图"))
        .child(ui::vertical(
            stack().h(px(36. * len.min(4) as f32)),
            &menu.scroll,
            rows,
        ));
    let mut wrapper = div().relative().child(inner).child(popup);
    macro_rules! bind {
        ($ty:ty,$key:expr) => {
            wrapper = wrapper.capture_action(cx.listener(move |s, _: &$ty, w, cx| {
                cx.stop_propagation();
                s.mention_key(node, $key, len, current, w, cx)
            }))
        };
    }
    bind!(MoveUp, "up");
    bind!(MoveDown, "down");
    bind!(Escape, "escape");
    bind!(Enter, "enter");
    bind!(IndentInline, "tab");
    wrapper.capture_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
        let key = e.keystroke.key.as_str();
        if matches!(key, "up" | "down" | "escape" | "enter" | "tab") {
            cx.stop_propagation();
            w.prevent_default();
            s.mention_key(node, key, len, current, w, cx)
        }
    }))
}
impl Studio {
    fn mention_menu(&mut self, node: bool) -> &mut Menu {
        if node {
            &mut self.board.graph.mentions
        } else {
            &mut self.agent.mentions
        }
    }
    fn choose_mention(&mut self, node: bool, j: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.mention_menu(node).close();
        if node {
            if let Some(id) = self
                .board
                .graph
                .selected
                .iter()
                .chain(&self.board.selected.ids)
                .next()
                .cloned()
            {
                self.insert_node_ref(id, j, w, cx)
            }
        } else {
            self.insert_agent_ref(j, w, cx)
        }
    }
    fn mention_key(
        &mut self,
        node: bool,
        key: &str,
        len: usize,
        j: usize,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if ime::marked(w, cx) {
            return;
        }
        let menu = self.mention_menu(node);
        match key {
            "escape" => menu.close(),
            "up" | "down" => menu.step(len, key == "up"),
            _ => self.choose_mention(node, j, w, cx),
        }
        cx.notify()
    }
}
#[core::prelude::v1::test]
fn completion_cursor_and_wrap() {
    for key in ["enter", "tab", "up", "down", "escape", "backspace"] {
        assert!(ime::owns(key, true));
        assert!(!ime::owns(key, false))
    }
    assert!(triggered("图@后", 4));
    assert!(!triggered("@图1 ", 6));
    let mut m = Menu::default();
    m.step(3, true);
    assert_eq!(m.active, Some(2));
    m.step(3, false);
    assert_eq!(m.active, Some(0));
    m.close();
    assert!(m.active.is_none())
}

pub(super) fn picker_row(d: Stateful<Div>, a: &Asset, pic: Option<media::Media>) -> Stateful<Div> {
    let info = a.width.zip(a.height).map_or_else(
        || a.format.clone(),
        |(w, h)| format!("{} {w}×{h}", a.format),
    );
    row_preview(
        d.w_full()
            .h(px(52.))
            .pr_3()
            .hover(|d| d.bg(rgb(0x333945)))
            .child(
                div()
                    .w(px(48.))
                    .h(px(42.))
                    .flex_shrink_0()
                    .child(agent::thumbnail(pic.clone())),
            )
            .child(div().flex_1().min_w_0().truncate().child(a.name.clone()))
            .child(div().text_xs().text_color(rgb(0xa5aaba)).child(info)),
        a,
        pic,
    )
}
fn row_preview(d: Stateful<Div>, a: &Asset, pic: Option<media::Media>) -> Stateful<Div> {
    let name = a.name.clone();
    let ratio = a.width.unwrap_or(1).max(1) as f32 / a.height.unwrap_or(1).max(1) as f32;
    d.tooltip(move |_, cx| cx.new(|_| Zoom(pic.clone(), name.clone(), ratio)).into())
}
struct Zoom(Option<media::Media>, String, f32);
impl Render for Zoom {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        stack()
            .w(px(256.))
            .rounded_xl()
            .bg(rgb(0x1c1e26))
            .shadow_lg()
            .p_2()
            .gap_1()
            .items_center()
            .child(
                div()
                    .w(px(240. * self.2.min(1.)))
                    .h(px(240. / self.2.max(1.)))
                    .child(agent::thumbnail(self.0.clone())),
            )
            .child(div().text_xs().w_full().child(self.1.clone()))
    }
}
pub(super) fn tray() -> Div {
    stack()
        .flex_shrink_0()
        .p_2()
        .rounded_xl()
        .bg(rgb(0x14161c))
        .border_1()
        .border_color(rgba(0xffffff0e))
}
pub(super) const COMPACT: f32 = 44.;
fn tile_side(node: bool) -> f32 {
    if node { 60. } else { COMPACT }
}
#[core::prelude::v1::test]
fn reference_density() {
    assert_eq!(tile_side(false), 44.);
    assert_eq!(tile_side(true), 60.);
}

pub(super) fn plus(id: Option<String>, cx: &Context<Studio>) -> Stateful<Div> {
    let area = Region::default();
    let anchor = area.clone();
    let side = tile_side(id.is_some());
    button(
        if id.is_some() {
            "node-add-ref"
        } else {
            "agent-add-ref"
        },
        "+",
        cx,
        move |s, w, cx| {
            match &id {
                Some(id) => s.open_refs(id.clone(), w, cx),
                None => s.pick_for_chat(w, cx),
            }
            let b = anchor.get();
            let below = b.origin.y + b.size.height + px(6.);
            let top = if below + px(340.) <= w.viewport_size().height {
                below
            } else {
                b.origin.y - px(338.)
            };
            s.board.graph.picker_at = point(b.origin.x, top)
        },
    )
    .size(px(side))
    .relative()
    .child(measure(area))
    .justify_center()
    .text_xl()
    .rounded_xl()
    .bg(rgb(0x212530))
    .hover(|d| d.text_color(rgb(0x7dd3fc)).bg(rgb(0x26364a)))
    .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("添加参考图").build(w, cx))
    .child(
        canvas(
            |_, _, _| (),
            |b, _, w, _| {
                for i in 0..7 {
                    let x = px(7. + 7. * i as f32);
                    for y in [px(1.), px(58.)] {
                        for (dx, dy, width, height) in [(x, y, 4., 1.), (y, x, 1., 4.)] {
                            w.paint_quad(fill(
                                Bounds::new(b.origin + point(dx, dy), size(px(width), px(height))),
                                rgb(0x596278),
                            ))
                        }
                    }
                }
            },
        )
        .absolute()
        .inset_0(),
    )
}
pub(super) fn input_frame(node: bool, focused: bool, cx: &Context<Studio>) -> Div {
    div()
        .relative()
        .h(px(if node { 116. } else { 94. }))
        .rounded_xl()
        .bg(rgb(0x12141a))
        .border_1()
        .border_color(rgba(if focused { 0x70c5ff99 } else { 0xffffff12 }))
        .p_2()
        .pr_8()
        .text_sm()
        .child(
            button(
                if node { "node-full" } else { "agent-full" },
                "",
                cx,
                move |s, w, cx| s.full_prompt(node, w, cx),
            )
            .absolute()
            .top_1()
            .right_1()
            .px_1()
            .child(icon("expand-output"))
            .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("浮起编辑").build(w, cx)),
        )
}

pub(super) fn preview(j: usize, a: &Asset, pic: Option<media::Media>) -> Stateful<Div> {
    let image = agent::thumbnail(pic.clone());
    let label = format!("图{} · {}", j + 1, a.name);
    let aspect = a.width.unwrap_or(1).max(1) as f32 / a.height.unwrap_or(1).max(1) as f32;
    div()
        .id(("preview-ref", j))
        .tooltip(move |_, cx| cx.new(|_| Zoom(pic.clone(), label.clone(), aspect)).into())
        .relative()
        .size_full()
        .child(image)
        .child(badge(j))
}
