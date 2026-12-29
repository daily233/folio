use super::*;

pub(super) fn toolbar(id: &'static str) -> Stateful<Div> {
    bar()
        .id(id)
        .absolute()
        .occlude()
        .max_w_full()
        .overflow_x_scroll()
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
