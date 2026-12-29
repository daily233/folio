use super::*;
pub(super) const WIDTH: f32 = 316.;
pub(super) fn shell(header: Div, body: Div, footer: Div, id: &'static str) -> Div {
    stack()
        .w(px(WIDTH))
        .h_full()
        .flex_shrink_0()
        .bg(rgb(0x18181e))
        .border_l_1()
        .border_color(rgba(0xffffff14))
        .text_xs()
        .child(
            header
                .gap_2()
                .px_3p5()
                .py_2p5()
                .flex_shrink_0()
                .border_b_1()
                .border_color(rgba(0xffffff12))
                .bg(rgb(0x1b1c23)),
        )
        .child(body.id(id).flex_1().overflow_y_scroll().p_3().gap_3())
        .child(
            footer
                .flex_shrink_0()
                .gap_2()
                .p_3()
                .border_t_1()
                .border_color(rgba(0xffffff12))
                .bg(rgb(0x1b1c23)),
        )
}
pub(super) fn title(key: &'static str, label: &'static str) -> Div {
    bar()
        .gap_2()
        .flex_1()
        .text_sm()
        .font_weight(FontWeight::BOLD)
        .child(icon(key).text_color(rgb(0x7dd3fc)))
        .child(label)
}
pub(super) fn card(name: &'static str) -> Div {
    stack()
        .flex_shrink_0()
        .bg(rgb(0x202129))
        .rounded_xl()
        .border_1()
        .border_color(rgba(0xffffff10))
        .p_3()
        .gap_2p5()
        .child(ui::heading(name).text_color(rgb(0x8e93a6)))
}
pub(super) fn segments() -> Div {
    bar()
        .bg(rgb(0x14151a))
        .p_1()
        .rounded_lg()
        .border_1()
        .border_color(rgba(0xffffff0e))
}
pub(super) fn segment(b: Stateful<Div>, active: bool) -> Stateful<Div> {
    b.flex_1()
        .px_0()
        .justify_center()
        .h(px(26.))
        .when(active, |b| b.bg(rgb(0x264b6b)).text_color(rgb(0xe0f2fe)))
}
pub(super) fn conflict(policy: depth::ConflictPolicy, cx: &Context<Studio>) -> Div {
    use depth::ConflictPolicy::*;
    segments().children(
        [("递进命名", Increment), ("覆盖同名", Overwrite)].map(|(label, p)| {
            segment(
                button(label, label, cx, move |s, _, _| s.board.conflict = p),
                policy == p,
            )
        }),
    )
}
pub(super) fn badge(text: String) -> Div {
    div()
        .font_family("Consolas")
        .px_1p5()
        .py_0p5()
        .rounded_sm()
        .bg(rgb(0x14151a))
        .text_color(rgb(0xcbd5e1))
        .child(text)
}
pub(super) fn cta(
    b: Stateful<Div>,
    key: &'static str,
    label: &'static str,
    primary: bool,
) -> Stateful<Div> {
    b.flex_1()
        .justify_center()
        .h(px(34.))
        .rounded_lg()
        .bg(rgb(if primary { 0x38bdf8 } else { 0x30323e }))
        .when(primary, |d| d.text_color(rgb(0x0c2539)))
        .hover(move |d| {
            d.bg(rgb(if primary { 0x7dd3fc } else { 0x404454 }))
                .text_color(rgb(if primary { 0x0c2539 } else { 0xffffff }))
        })
        .child(icon(key).when(primary, |i| i.text_color(rgb(0x0c2539))))
        .child(label)
}
pub(super) fn track(d: Div, x: f32, center: bool) -> Div {
    let x = x.clamp(0., 1.);
    let start: f32 = if center { 0.5 } else { 0. };
    let color = if center && x > 0.5 {
        0xfbbf84
    } else {
        0x38bdf8
    };
    d.w_full()
        .h(px(20.))
        .flex_shrink_0()
        .rounded_md()
        .hover(|d| d.bg(rgba(0xffffff08)))
        .child(
            div()
                .absolute()
                .top(px(8.))
                .w_full()
                .h(px(4.))
                .bg(rgb(0x424552))
                .rounded_full(),
        )
        .child(
            div()
                .absolute()
                .top(px(8.))
                .left(relative(start.min(x)))
                .w(relative((x - start).abs()))
                .h(px(4.))
                .bg(rgb(color))
                .rounded_full(),
        )
        .when(center, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(6.))
                    .left(relative(0.5))
                    .h(px(8.))
                    .w(px(1.))
                    .bg(rgb(0xafb3c7)),
            )
        })
        .child(
            div()
                .absolute()
                .top(px(4.))
                .left(relative(x))
                .ml(px(-6.))
                .size(px(12.))
                .rounded_full()
                .border_2()
                .border_color(rgb(0x101117))
                .bg(rgb(0xe0f2fe)),
        )
}
