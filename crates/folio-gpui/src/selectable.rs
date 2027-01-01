use super::*;
use crate::selection::{Row, Selection, hit, row};
#[derive(Default)]
struct Active {
    selection: Selection,
    dragging: bool,
    layout: Option<TextLayout>,
}
impl Global for Active {}

fn locate(
    layout: &TextLayout,
    text: &str,
    p: Point<Pixels>,
    clicks: usize,
) -> std::ops::Range<usize> {
    let bounds = layout.bounds();
    let local = p - bounds.origin;
    let h = layout.line_height();
    // Probe the row centre, never the shared edge of two WrappedLines.
    let y = match row(local.y.into(), h.into(), bounds.size.height.into()) {
        Row::Above => return 0..0,
        Row::Below => return text.len()..text.len(),
        Row::Centre(y) => bounds.origin.y + px(y),
    };
    let edge = |x: Pixels| {
        layout
            .index_for_position(point(bounds.origin.x + x, y))
            .unwrap_or_else(|i| i)
    };
    let start = edge(px(-1.)).min(text.len());
    let Some(prefix) = text.get(..start) else {
        return text.len()..text.len();
    };
    let base = prefix.rfind('\n').map_or(0, |i| i + 1);
    let Some(line) = layout.line_layout_for_index(start) else {
        return text.len()..text.len();
    };
    let glyphs = &line.unwrapped_layout;
    let end = edge(glyphs.width + px(1.));
    let x = glyphs.x_for_index(start - base) + local.x;
    let index = if clicks == 2 {
        glyphs.index_for_x(x).unwrap_or(line.len())
    } else {
        glyphs.closest_index_for_x(x)
    };
    hit(text, start..end, base + index, clicks)
}

pub fn begin(cx: &mut App) {
    cx.default_global::<Active>().layout = None;
}
fn copy(cx: &mut App) -> bool {
    let a = cx.global::<Active>();
    if a.layout.is_some()
        && let Some(text) = a.selection.copy()
    {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.stop_propagation();
        return true;
    }
    false
}
pub fn key(e: &KeyDownEvent, cx: &mut App) -> bool {
    let m = &e.keystroke.modifiers;
    m.control && !m.shift && !m.alt && e.keystroke.key == "c" && copy(cx)
}

fn drag(p: Point<Pixels>, held: bool, cx: &mut Context<Studio>) {
    if !cx.global::<Active>().dragging {
        return;
    }
    let active = cx.global_mut::<Active>();
    active.dragging = held;
    if let Some(layout) = &active.layout {
        active.selection.head = locate(layout, &active.selection.text, p, 1).end;
        cx.stop_propagation();
        cx.notify();
    }
}

pub fn root(d: Div, cx: &Context<Studio>) -> Div {
    let down = cx.listener(|_, _: &MouseDownEvent, _, cx| {
        if !cx.global::<Active>().selection.id.is_empty() {
            cx.set_global(Active::default());
            cx.notify();
        }
    });
    let motion = cx.listener(|_, e: &MouseMoveEvent, _, cx| {
        drag(e.position, e.pressed_button == Some(MouseButton::Left), cx)
    });
    let release = cx.listener(|_, e: &MouseUpEvent, _, cx| {
        if e.button == MouseButton::Left {
            drag(e.position, false, cx)
        }
    });
    d.capture_action(|_: &gpui_component::input::Copy, _, cx| {
        copy(cx);
    })
    .child(
        canvas(
            |_, _, _| (),
            move |_, _, w, _| {
                w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                    if phase.capture() {
                        down(e, w, cx)
                    }
                });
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
}

pub fn selectable(id: String, text: &str, _: &mut Window, cx: &mut Context<Studio>) -> Div {
    let active = cx.global::<Active>();
    let mut styled = StyledText::new(text.to_owned());
    let mut block = div()
        .flex_shrink_0()
        .w_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .whitespace_normal()
        .cursor_text();
    if active.selection.id == id && active.selection.text == text {
        // Only publish a layout after its text has been measured and prepainted.
        let current = styled.layout().clone();
        block = block.child(
            canvas(
                |_, _, _| (),
                move |_, _, _, cx| {
                    cx.global_mut::<Active>().layout = Some(current);
                },
            )
            .absolute()
            .size_0(),
        );
        if let Some(range) = active.selection.range(&id, text) {
            styled = styled.with_highlights([(
                range,
                HighlightStyle {
                    background_color: Some(rgb(0x375783).into()),
                    ..Default::default()
                },
            )]);
        }
    }
    let layout = styled.layout().clone();
    let text = text.to_owned();
    block.child(styled).on_mouse_down(
        MouseButton::Left,
        cx.listener(move |_, e: &MouseDownEvent, w, cx| {
            w.prevent_default();
            cx.stop_propagation();
            let r = locate(&layout, &text, e.position, e.click_count);
            cx.set_global(Active {
                selection: Selection {
                    id: id.clone(),
                    text: text.clone(),
                    anchor: r.start,
                    head: r.end,
                },
                dragging: e.click_count == 1,
                layout: Some(layout.clone()),
            });
            cx.notify();
        }),
    )
}
