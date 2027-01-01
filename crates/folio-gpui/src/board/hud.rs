use super::*;

pub(super) fn toolbar(id: &'static str) -> Stateful<Div> {
    bar()
        .id(id)
        .occlude()
        .max_w_full()
        .bg(rgb(0x1e1f27))
        .border_1()
        .border_color(rgba(0xffffff1a))
        .rounded_xl()
        .shadow_2xl()
        .px_2()
        .py_1p5()
        .gap_2()
        .text_xs()
        .on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation()
        })
}
pub(super) fn pill() -> Div {
    bar()
        .flex_shrink_0()
        .gap_0p5()
        .p_0p5()
        .rounded_lg()
        .bg(rgb(0x14151a))
}
pub(super) fn divider() -> Div {
    div()
        .flex_shrink_0()
        .w(px(1.))
        .h(px(20.))
        .bg(rgba(0xffffff14))
}
pub(super) fn active(b: Stateful<Div>, selected: bool) -> Stateful<Div> {
    b.h(px(26.))
        .justify_center()
        .rounded_md()
        .when(selected, |b| b.bg(rgb(0x264b6b)).text_color(rgb(0xe0f2fe)))
}
pub(super) fn swatch(b: Stateful<Div>, color: u32, selected: bool) -> Stateful<Div> {
    b.size(px(22.))
        .px_0()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(rgba(if selected { 0x7dd3fcff } else { 0xffffff00 }))
        .child(
            div()
                .size(px(16.))
                .rounded_full()
                .border_1()
                .border_color(rgba(0xffffff40))
                .bg(rgba(color))
                .when(color == 0, |d| {
                    d.child(icon("transparent").size(px(14.)).text_color(rgb(0xfb7185)))
                }),
        )
}

pub(super) fn line_toggle(mode: nodes::LineMode, cx: &Context<Studio>) -> Stateful<Div> {
    use nodes::LineMode::*;
    let (symbol, tip) = match mode {
        All => ("lines-all", "连线：全部显示 · 点击切换为精简（仅选中显示）"),
        Compact => (
            "lines-compact",
            "连线：精简（仅选中显示） · 点击隐藏全部连线",
        ),
        Hidden => ("lines-hidden", "连线：已隐藏 · 点击切换为全部显示"),
    };
    button("line-mode", "", cx, |s, _, _| {
        s.board.line_mode = s.board.line_mode.next();
    })
    .child(
        icon(symbol)
            .when(mode == Compact, |i| i.text_color(rgb(0x7dd3fc)))
            .when(mode == Hidden, |i| i.text_color(rgb(0x9ca3af))),
    )
    .when(mode == Compact, |d| d.bg(rgb(0x264b6b)))
    .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip).build(w, cx))
}

// Keep the selection that opened the list so replacing it with another
// selection of the same size also dismisses the menu.
pub(super) struct ArrangeMenu {
    items: HashSet<String>,
    nodes: HashSet<String>,
    scroll: ScrollHandle,
    button_offset: f32,
}

impl CanvasState {
    pub(super) fn sync_selection_hud(&mut self, blocked: bool) -> bool {
        let show = self.active.is_some()
            && self.selected.ids.len() + self.graph.selected.len() >= 2
            && !blocked
            && self.drag.is_none()
            && self.editing.is_none()
            && self.panel.is_empty()
            && self.graph.compare.is_none()
            && self.graph.expanded.is_none()
            && !self.picking()
            && self.ink.tool == Tool::Off
            && self.draft.is_none()
            && self.graph.wire.is_none()
            && self.naming.is_none()
            && self.right.is_none()
            && self.conflicts.is_empty();
        if self.arrange_menu.as_ref().is_some_and(|menu| {
            !show || menu.items != self.selected.ids || menu.nodes != self.graph.selected
        }) {
            self.arrange_menu = None;
        }
        show
    }
    fn open_arrange_menu(&mut self, button_offset: f32) {
        if self.selected.ids.len() >= 2 {
            self.arrange_menu = Some(ArrangeMenu {
                items: self.selected.ids.clone(),
                nodes: self.graph.selected.clone(),
                scroll: ScrollHandle::default(),
                button_offset,
            });
        }
    }
    pub(crate) fn escape_arrange_menu(&mut self, key: &str) -> bool {
        key == "escape" && self.arrange_menu.take().is_some()
    }
    pub(super) fn arrange_selection(&mut self, op: &str) {
        self.arrange_menu = None;
        if let Some(b) = &mut self.active {
            layout::arrange(&mut b.items, &self.selected.ids, op);
        }
    }
}

fn selection_button(
    b: Stateful<Div>,
    symbol: &'static str,
    tip: &'static str,
    on: bool,
) -> Stateful<Div> {
    active(b, on)
        .size(px(45.))
        .rounded_lg()
        .p_0()
        .child(icon(symbol).size(px(27.)))
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip).build(w, cx))
}

pub(super) fn selection(area: Div, st: &CanvasState, cx: &Context<Studio>) -> Div {
    let count = st.selected.ids.len() + st.graph.selected.len();
    let grouped = st.grouped();
    let open = st.arrange_menu.is_some();
    let tools = toolbar("selection-hud")
        .overflow_hidden()
        .min_w_0()
        .min_h_0()
        .gap(px(9.))
        .h(px(66.))
        .px(px(16.))
        .py_0()
        .rounded_2xl()
        .bg(rgb(0x1b1c22))
        .shadow_lg()
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .child(
            div()
                .min_w_0()
                .truncate()
                .whitespace_nowrap()
                .text_size(px(18.))
                .text_color(rgb(0xd4d6e2))
                .child(format!("已选择 {count} 项")),
        )
        .child(divider().h(px(27.)))
        .when(st.selected.ids.len() >= 2, |d| {
            // Outside mouse-down also closes the list. Use the rendered
            // state to avoid reopening it on the same press.
            let anchor = Region::default();
            let trigger = bar()
                .id("selection-layout")
                .relative()
                .child(measure(anchor.clone()))
                .cursor_pointer()
                .flex_shrink_0()
                .hover(|d| d.bg(rgb(0x383f50)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        cx.stop_propagation();
                        w.focus(&s.focus);
                        if open {
                            s.board.arrange_menu = None;
                        } else {
                            let offset = anchor.get().center().x - s.board.region.get().center().x;
                            s.board.open_arrange_menu(f32::from(offset));
                        }
                        cx.notify();
                    }),
                );
            d.child(selection_button(trigger, "grid", "排列素材", open))
        })
        .child(selection_button(
            button("selection-group", "", cx, move |s, _, _| {
                s.group_action(grouped)
            }),
            controls::action_icon("打组"),
            if grouped { "取消打组" } else { "打组" },
            grouped,
        ));
    let area = area.child(
        bar()
            .absolute()
            .bottom(px(20.))
            .w_full()
            .justify_center()
            .child(tools),
    );
    let Some(menu) = &st.arrange_menu else {
        return area;
    };
    // A sibling of the clipped toolbar, constrained to the canvas viewport.
    let size = st.region.get().size;
    let width = (f32::from(size.width) - 8.).clamp(0., 258.);
    let full_height = 45. * layout::ACTIONS.len() as f32 + 13. + 20.;
    let height = (f32::from(size.height) - 104.).clamp(0., full_height);
    let left = ((f32::from(size.width) - width) * 0.5 + menu.button_offset)
        .clamp(0., (f32::from(size.width) - width - 4.).max(0.));
    let mut rows = stack()
        .id("selection-layout-list")
        .size_full()
        .min_w_0()
        .min_h_0();
    for (j, op) in layout::ACTIONS.into_iter().enumerate() {
        if j == 3 {
            rows = rows.child(
                div()
                    .h(px(1.))
                    .my(px(6.))
                    .flex_shrink_0()
                    .bg(rgba(0xffffff14)),
            );
        }
        let label = if op == "选区紧密排布" {
            "宫格排列"
        } else {
            op
        };
        rows = rows.child(
            button(("selection-action", j), "", cx, move |s, w, cx| {
                s.action(op, w, cx)
            })
            .w_full()
            .min_w_0()
            .h(px(45.))
            .px(px(12.))
            .gap(px(10.))
            .rounded_lg()
            .text_size(px(17.))
            .overflow_hidden()
            .child(icon(controls::action_icon(op)).size(px(22.)))
            .child(div().min_w_0().truncate().child(label)),
        );
    }
    area.child(
        stack()
            .absolute()
            .bottom(px(96.))
            .left(px(left))
            .w(px(width))
            .h(px(height))
            .occlude()
            .overflow_hidden()
            .min_h_0()
            .min_w_0()
            .p(px(9.))
            .rounded_2xl()
            .shadow_lg()
            .bg(rgb(0x1b1c22))
            .border_1()
            .border_color(rgba(0xffffff1a))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|s, _, _, cx| {
                    cx.stop_propagation();
                    s.board.arrange_menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .on_mouse_down_out(cx.listener(|s, _, _, cx| {
                s.board.arrange_menu = None;
                cx.notify();
            }))
            .child(ui::vertical(
                stack().h(px((height - 20.).max(0.))),
                &menu.scroll,
                rows,
            )),
    )
}

#[core::prelude::v1::test]
fn selection_hud_visibility() {
    let mut st = photo_state();
    st.active.as_mut().unwrap().items[0].kind = "note".into();
    st.selected.select("p".into(), false);
    assert!(st.note_hud().is_some());
    assert!(!st.sync_selection_hud(false));
    st.selected.ids.insert("other".into());
    assert!(st.note_hud().is_none());
    assert!(st.sync_selection_hud(false));
    st.open_arrange_menu(0.);
    assert!(!st.sync_selection_hud(true));
    assert!(st.arrange_menu.is_none());
    st.canvas_pick = Some(CanvasPick::AgentRef);
    assert!(!st.sync_selection_hud(false));
    st.canvas_pick = None;
    st.drag = Some((Gesture::Move, Default::default()));
    assert!(!st.sync_selection_hud(false));
    st.drag = None;
    st.editing = Some("p".into());
    assert!(!st.sync_selection_hud(false));
    st.editing = None;
    st.panel = "搜索";
    assert!(!st.sync_selection_hud(false));
    st.panel = "";
    st.ink.tool = Tool::Pen;
    assert!(!st.sync_selection_hud(false));
    st.ink.tool = Tool::Off;
    st.selected.ids.remove("other");
    st.graph.selected.insert("one".into());
    assert!(st.sync_selection_hud(false));
    st.selected.ids.clear();
    st.graph.selected.insert("two".into());
    assert!(st.sync_selection_hud(false));
    st.open_arrange_menu(0.);
    assert!(st.arrange_menu.is_none());
    st.active = None;
    assert!(!st.sync_selection_hud(false));
}

#[core::prelude::v1::test]
fn selection_menu_dismissal() {
    let mut st = photo_state();
    st.selected.ids = HashSet::from(["p".into(), "other".into()]);
    st.open_arrange_menu(0.);
    assert!(!st.escape_arrange_menu("enter"));
    assert!(st.escape_arrange_menu("escape"));
    assert!(!st.escape_arrange_menu("escape"));
    assert!(st.active.is_some() && st.selected.ids.len() == 2);
    st.open_arrange_menu(0.);
    st.selected.ids.remove("p");
    st.selected.ids.insert("new".into());
    assert!(st.sync_selection_hud(false));
    assert!(st.arrange_menu.is_none());
}

#[core::prelude::v1::test]
fn selection_actions_share_layout_and_groups() {
    let mut st = photo_state();
    st.selected.ids = HashSet::from(["p".into(), "other".into()]);
    for op in layout::ACTIONS {
        let mut expected = st.active.as_ref().unwrap().items.clone();
        layout::arrange(&mut expected, &st.selected.ids, op);
        st.open_arrange_menu(0.);
        st.arrange_selection(op);
        assert_eq!(st.active.as_ref().unwrap().items, expected);
        assert!(st.arrange_menu.is_none());
    }
    assert!(!st.grouped());
    assert!(st.regroup(false));
    assert!(st.grouped());
    assert!(st.regroup(true));
    assert!(!st.grouped());
}
