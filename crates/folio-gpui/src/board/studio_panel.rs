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

pub(super) fn toggle(enabled: bool) -> Div {
    bar()
        .w(px(34.))
        .h(px(18.))
        .px(px(2.))
        .rounded_full()
        .bg(rgb(if enabled { 0x38bdf8 } else { 0x353744 }))
        .when(enabled, |d| d.justify_end())
        .child(div().size(px(14.)).bg(rgb(0xffffff)).rounded_full())
}

pub(super) struct Numeric {
    item: String,
    depth: bool,
    index: usize,
    input: Entity<InputState>,
    initial: String,
}
fn parse_number(text: &str, depth: bool, n: usize) -> Option<f32> {
    let v = text.trim().parse::<f32>().ok().filter(|v| v.is_finite())?;
    let (min, max) = if depth {
        let (min, span) = depth_panel::range(n);
        (min, min + span)
    } else {
        grading::range(n)
    };
    Some(v.clamp(min, max))
}

#[core::prelude::v1::test]
fn numeric_bounds() {
    assert_eq!(parse_number(" +9.1 ", false, 3), Some(4.));
    assert_eq!(parse_number("-1", true, 2), Some(0.2));
    assert_eq!(parse_number("500", false, 12), Some(180.));
    assert_eq!(parse_number("-1", false, 10), Some(0.02));
    for text in ["", "NaN", "inf", "1.2.3"] {
        assert_eq!(parse_number(text, true, 0), None);
    }
}
impl CanvasState {
    pub(crate) fn cancel_numeric(&mut self) -> bool {
        self.numeric.take().is_some()
    }
    fn apply_numeric(&mut self, edit: Numeric, value: &str) -> bool {
        if value == edit.initial {
            return false;
        }
        let Some(val) = parse_number(value, edit.depth, edit.index) else {
            return false;
        };
        let Some(item) = self
            .active
            .as_mut()
            .and_then(|b| b.items.iter_mut().find(|i| i.id == edit.item))
        else {
            return false;
        };
        let n = edit.index;
        if edit.depth {
            let mut p = depth::DepthParams::parse(item.depth_json.as_deref());
            *p.slider(n) = val;
            item.depth_json = p.encode();
        } else {
            let mut g = crate::grade::Grade::parse(item.grade_json.as_deref());
            if n >= 8 && g.mask.is_none() {
                return false;
            }
            *g.slider(n) = val;
            item.grade_json = g.encode();
        }
        true
    }
}
pub(super) fn number(
    edit: Option<&Numeric>,
    depth: bool,
    index: usize,
    text: String,
    cx: &Context<Studio>,
) -> Div {
    if let Some(e) = edit.filter(|e| e.index == index && e.depth == depth) {
        return div().w(px(72.)).h(px(24.)).child(
            Input::new(&e.input)
                .appearance(false)
                .size_full()
                .p_0()
                .bg(rgb(0x14151a))
                .border_1()
                .border_color(rgb(0x38bdf8)),
        );
    }
    badge(text.clone())
        .cursor_pointer()
        .hover(|d| d.bg(rgb(0x264b6b)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, _: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                let Some(item) = s.board.selected.current.clone() else {
                    return;
                };
                let input = cx.new(|cx| InputState::new(w, cx));
                cx.subscribe_in(&input, w, |s, input, event: &InputEvent, w, cx| {
                    let enter = matches!(event, InputEvent::PressEnter { .. });
                    if (enter || matches!(event, InputEvent::Blur))
                        && s.board.numeric.as_ref().is_some_and(|n| n.input == *input)
                    {
                        let edit = s.board.numeric.take().unwrap();
                        if s.board.apply_numeric(edit, &input.read(cx).value()) {
                            s.save_board();
                        }
                        if enter {
                            w.focus(&s.focus);
                        }
                        cx.notify();
                    }
                })
                .detach();

                if let Some(old) = s.board.numeric.take() {
                    let value = old.input.read(cx).value();
                    if s.board.apply_numeric(old, &value) {
                        s.save_board();
                    }
                }
                input.update(cx, |i, cx| {
                    i.set_value(text.clone(), w, cx);
                    i.focus(w, cx)
                });
                s.board.numeric = Some(Numeric {
                    item,
                    depth,
                    index,
                    input,
                    initial: text.clone(),
                });
                cx.notify();
            }),
        )
}
