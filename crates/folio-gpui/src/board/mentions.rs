use super::*;
use gpui_component::input::{Enter, Escape, IndentInline, MoveDown, MoveUp, Position};

#[derive(Default)]
pub(super) struct Menu {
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
        .text_xs()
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
pub(super) fn tile(id: Option<String>, j: usize, image: Div, cx: &Context<Studio>) -> Div {
    div()
        .relative()
        .size_full()
        .cursor_pointer()
        .child(image)
        .child(badge(j))
        .on_mouse_down(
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
            if let Some(id) = self.board.graph.selected.iter().next().cloned() {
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
