use super::*;
use gpui_component::input::{Enter, Escape, IndentInline, MoveDown, MoveUp, Position};

#[derive(Default)]
pub(super) struct Menu {
    pub(super) focused: bool,
    active: Option<usize>,
    enter_down: bool,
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
    pub(super) fn blur(&mut self) {
        self.focused = false;
        self.enter_down = false;
        self.close();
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
pub(super) type Preview = (Arc<Asset>, media::Effects);
pub(super) fn thumbnail(
    decoder: &mut Decoder,
    a: &Arc<Asset>,
    fx: &media::Effects,
) -> Option<media::Media> {
    let tier = media::Tier::screen(240. * decoder.scale_factor as f64);
    decoder.effects(a, tier, fx.clone())
}
pub(super) fn tile(
    id: Option<String>,
    j: usize,
    a: &Arc<Asset>,
    fx: &media::Effects,
    decoder: &mut Decoder,
    cx: &Context<Studio>,
) -> Stateful<Div> {
    let pic = thumbnail(decoder, a, fx);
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EnterIntent {
    Ignore,
    Newline,
    Complete(usize),
    Submit,
}
fn enter_intent(
    composing: bool,
    shift: bool,
    held: bool,
    selected: Option<usize>,
    expanded: bool,
) -> EnterIntent {
    if composing || held {
        EnterIntent::Ignore
    } else if shift {
        EnterIntent::Newline
    } else if let Some(index) = selected {
        EnterIntent::Complete(index)
    } else if expanded {
        EnterIntent::Newline
    } else {
        EnterIntent::Submit
    }
}

#[derive(Clone, Copy)]
pub(super) enum Editor {
    Agent,
    Node,
    Expanded(bool),
}
impl Editor {
    fn node(self) -> bool {
        matches!(self, Self::Node | Self::Expanded(true))
    }
    fn expanded(self) -> bool {
        matches!(self, Self::Expanded(_))
    }
}

// GPUI dispatches bound actions before falling back to raw key events.
// Both paths must decide about composition and Shift before accepting a mention.
fn prompt_keys(
    inner: Div,
    editor: Editor,
    field: &Entity<InputState>,
    len: usize,
    cx: &Context<Studio>,
) -> Div {
    let field = field.clone();
    let enter =
        move |s: &mut Studio, shift: bool, held: bool, w: &mut Window, cx: &mut Context<Studio>| {
            cx.stop_propagation();
            let node = editor.node();
            // A bound Enter action carries no repeat flag. Do not let a held
            // confirmation become a submission after the popup disappears.
            let menu = s.mention_menu(node);
            let repeated = std::mem::replace(&mut menu.enter_down, true);
            let selected = menu.active.filter(|_| len > 0).map(|i| i.min(len - 1));
            let intent = enter_intent(
                ime::marked(w, cx),
                shift,
                held || repeated,
                selected,
                editor.expanded(),
            );
            if intent != EnterIntent::Ignore {
                w.prevent_default();
            }
            match intent {
                EnterIntent::Newline => {
                    s.mention_menu(node).close();
                    field.update(cx, |f, cx| f.replace("\n", w, cx));
                }
                EnterIntent::Complete(j) => s.choose_mention(node, j, w, cx),
                EnterIntent::Submit if node => s.submit_node_prompt(),
                EnterIntent::Submit => s.agent_send(w, cx),
                EnterIntent::Ignore => return,
            }
            cx.notify();
        };
    let action = enter.clone();
    inner
        .capture_action(cx.listener(move |s, e: &Enter, w, cx| {
            action(s, e.secondary || w.modifiers().shift, false, w, cx);
        }))
        .capture_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
            if e.keystroke.key == "enter" {
                enter(s, e.keystroke.modifiers.shift, e.is_held, w, cx);
            }
        }))
        .capture_key_up(cx.listener(move |s, e: &KeyUpEvent, _, _| {
            if e.keystroke.key == "enter" {
                s.mention_menu(editor.node()).enter_down = false;
            }
        }))
}

fn wrap(
    inner: Div,
    menu: &Menu,
    editor: Editor,
    field: &Entity<InputState>,
    assets: &[Preview],
    decoder: &mut Decoder,
    cx: &Context<Studio>,
) -> Div {
    let node = editor.node();
    let len = assets.len();
    let inner = prompt_keys(inner, editor, field, len, cx);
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
    for (j, (a, fx)) in assets.iter().enumerate() {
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
                .child(
                    div()
                        .size(px(30.))
                        .child(agent::thumbnail(thumbnail(decoder, a, fx))),
                )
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
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(cx.listener(move |s, _, _, cx| {
            s.mention_menu(node).close();
            cx.notify();
        }))
        .w(px(256.))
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
    let mut wrapper = div()
        .relative()
        .min_h_0()
        .min_w_0()
        .w_full()
        .when(editor.expanded(), |d| d.flex().flex_col().flex_1())
        .child(inner)
        .child(
            div()
                .absolute()
                .left_0()
                .size_0()
                .when(editor.expanded(), |d| d.bottom(px(32.)))
                .when(!editor.expanded(), |d| d.top_0())
                .child(deferred(
                    anchored()
                        .anchor(Corner::BottomLeft)
                        .snap_to_window_with_margin(px(8.))
                        .child(popup),
                )),
        );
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
    bind!(IndentInline, "tab");
    wrapper.capture_key_down(cx.listener(move |s, e: &KeyDownEvent, w, cx| {
        let key = e.keystroke.key.as_str();
        if matches!(key, "up" | "down" | "escape" | "tab") {
            cx.stop_propagation();
            w.prevent_default();
            s.mention_key(node, key, len, current, w, cx)
        }
    }))
}
impl Studio {
    pub(super) fn mention_menu(&mut self, node: bool) -> &mut Menu {
        if node {
            &mut self.board.graph.mentions
        } else {
            &mut self.agent.mentions
        }
    }
    fn choose_mention(&mut self, node: bool, j: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.mention_menu(node).close();
        if self.board.graph.expanded == Some(node)
            && let Some(field) = &self.prompt_expanded
        {
            insert(field, j, false, w, cx);
            return;
        }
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
    assert!(m.active.is_none());
    m.enter_down = true;
    m.blur();
    assert!(!m.enter_down);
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
pub(crate) fn row_preview(d: Stateful<Div>, a: &Asset, pic: Option<media::Media>) -> Stateful<Div> {
    let video = a.file_type == "video";
    let name = if video {
        let dims = a
            .width
            .zip(a.height)
            .map(|(w, h)| format!(" · {w}×{h}"))
            .unwrap_or_default();
        format!("{}\n{}{dims}", a.name, video_label(a))
    } else {
        a.name.clone()
    };
    let ratio = a.width.unwrap_or(1).max(1) as f32 / a.height.unwrap_or(1).max(1) as f32;
    d.tooltip(move |_, cx| {
        cx.new(|_| Zoom(pic.clone(), name.clone(), ratio, video))
            .into()
    })
}
struct Zoom(Option<media::Media>, String, f32, bool);
impl Render for Zoom {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        stack()
            .w(px(256.))
            .overflow_hidden()
            .min_w_0()
            .min_h_0()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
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
                    .child(cover(self.0.clone(), self.3)),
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

fn dashes(side: f32) -> impl Iterator<Item = (f32, f32)> {
    let count = ((side - 14. + 3.) / 7.).floor().max(1.) as usize;
    let start = (side - (count as f32 * 7. - 3.)) / 2.;
    let end = (side - 2.).max(2.);
    (0..count).map(move |i| (start + i as f32 * 7., end))
}
#[core::prelude::v1::test]
fn centered_dashes() {
    for side in [44_f32, 60.] {
        let xs: Vec<_> = dashes(side)
            .map(|(x, end)| {
                assert_eq!(end + 1., side - 1.);
                x
            })
            .collect();
        assert_eq!(xs[0], side - xs.last().unwrap() - 4.);
        assert!(xs.iter().all(|&x| x >= 7. && x + 4. <= side - 7.));
        assert!(xs.windows(2).all(|p| p[1] - p[0] == 7.));
    }
}
pub(super) fn plus(id: Option<String>, dialogue: bool, cx: &Context<Studio>) -> Stateful<Div> {
    let area = Region::default();
    let anchor = area.clone();
    let side = tile_side(id.is_some());
    ui::button_base(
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
    .tooltip(move |w, cx| {
        gpui_component::tooltip::Tooltip::new(if dialogue {
            "添加参考素材"
        } else {
            "添加参考图"
        })
        .build(w, cx)
    })
    .child(
        canvas(
            |_, _, _| (),
            move |b, _, w, _| {
                for (start, end) in dashes(side) {
                    let x = px(start);
                    for y in [px(1.), px(end)] {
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
pub(super) fn copy_button(
    id: &'static str,
    prompt: impl Fn(&App) -> String + 'static,
    cx: &Context<Studio>,
) -> Stateful<Div> {
    copy_control(id, "复制提示词", "已复制提示词", prompt, cx)
}
fn copy_control(
    id: &'static str,
    label: &'static str,
    feedback: &'static str,
    prompt: impl Fn(&App) -> String + 'static,
    cx: &Context<Studio>,
) -> Stateful<Div> {
    bar()
        .id(id)
        .cursor_pointer()
        .rounded_md()
        .hover(|d| d.bg(rgb(0x353942)))
        .on_click(cx.listener(move |s, _, _, cx| {
            cx.stop_propagation();
            let text = prompt(cx);
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            s.toast = Some((feedback, std::time::Instant::now()));
            cx.notify();
        }))
        .child(icon("copy"))
        .size(px(TOOL_SIDE))
        .px_0()
        .justify_center()
        .on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation()
        })
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(label).build(w, cx))
}
fn field_copy(id: &'static str, field: &Entity<InputState>, cx: &Context<Studio>) -> Stateful<Div> {
    let field = field.clone();
    copy_button(
        id,
        move |cx| nodes::copy_text("", false, Some(field.read(cx).value().to_string())),
        cx,
    )
}
const TOOL_SIDE: f32 = 22.;
const SOFT_WRAP: bool = true;
pub(crate) fn prompt_state(w: &mut Window, cx: &mut Context<InputState>) -> InputState {
    InputState::new(w, cx).multi_line(true).soft_wrap(SOFT_WRAP)
}
// Every opening starts with a fresh layout, undo stack and IME state.
pub(crate) fn expanded_field(
    source: &Entity<InputState>,
    w: &mut Window,
    cx: &mut Context<Studio>,
) -> Entity<InputState> {
    let text = source.read(cx).value();
    cx.new(|cx| prompt_state(w, cx).default_value(text))
}

fn pending_text<'a>(expanded: &'a str, small: &str) -> Option<&'a str> {
    (expanded != small).then_some(expanded)
}

pub(crate) fn mirror(
    expanded: &Entity<InputState>,
    small: &Entity<InputState>,
    w: &mut Window,
    cx: &mut Context<Studio>,
) {
    let text = expanded.read(cx).value();
    if let Some(changed) = pending_text(&text, &small.read(cx).value()) {
        small.update(cx, |i, cx| i.set_value(changed.to_owned(), w, cx));
    }
}

#[core::prelude::v1::test]
fn expanded_text_sync() {
    let mut small = String::from("原文");
    let mut expanded = small.clone();
    expanded.push_str("\n@图1 中文");
    assert_eq!(small, "原文");
    small = pending_text(&expanded, &small).unwrap().to_owned();
    assert_eq!(small, expanded);
    assert_eq!(pending_text(&expanded, &small), None);
    assert_eq!(pending_text("", &small), Some(""));
}

pub(super) fn prompt_frame(focused: bool) -> Div {
    stack()
        .w_full()
        .overflow_hidden()
        .min_w_0()
        .min_h_0()
        .rounded_xl()
        .bg(rgb(0x12141a))
        .border_1()
        .border_color(rgba(if focused { 0x70c5ff99 } else { 0xffffff12 }))
        // Input already reserves 10px on the right when soft wrapping.
        .pl(px(10.))
        .pr_0()
        .pt_2()
        .pb_1()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}
pub(super) fn prompt_tools() -> Div {
    bar()
        .w_full()
        .h(px(TOOL_SIDE))
        .pr_2()
        .justify_end()
        .gap_0p5()
        .flex_shrink_0()
}
// The active thumb is 8px wide, inset 4px. Input anchors it outside
// its padding, so reserve only the 2px beyond its own 10px wrap margin.
const THUMB_CLEARANCE: f32 = 8. + 4. - 10.;
fn text_slot(field: &Entity<InputState>) -> Div {
    slot_bounds().child(
        Input::new(field)
            .appearance(false)
            .p_0()
            .pr(px(THUMB_CLEARANCE))
            .size_full(),
    )
}
fn slot_bounds() -> Div {
    div()
        .flex_1()
        .w_full()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
}
pub(super) fn input_frame(
    editor: Editor,
    menu: &Menu,
    field: &Entity<InputState>,
    interactive: bool,
    assets: &[Preview],
    decoder: &mut Decoder,
    cx: &Context<Studio>,
) -> Div {
    let node = editor.node();
    let copy_id = match editor {
        Editor::Agent => "agent-copy",
        Editor::Node => "node-copy",
        Editor::Expanded(_) => "expanded-copy",
    };
    let tools =
        prompt_tools()
            .child(field_copy(copy_id, field, cx))
            .when(!editor.expanded(), |d| {
                d.child(
                    button(
                        if node { "node-full" } else { "agent-full" },
                        "",
                        cx,
                        move |s, w, cx| s.full_prompt(node, w, cx),
                    )
                    .size(px(TOOL_SIDE))
                    .px_0()
                    .justify_center()
                    .child(icon("expand-output"))
                    .tooltip(|w, cx| {
                        gpui_component::tooltip::Tooltip::new("浮起编辑").build(w, cx)
                    }),
                )
            });
    let frame = prompt_frame(menu.focused);
    let frame = match editor {
        Editor::Expanded(_) => frame.flex_1().text_lg(),
        _ => frame
            .h(px(if node { 124. } else { 108. }))
            .flex_shrink_0()
            .text_sm(),
    };
    let frame = frame.child(text_slot(field)).child(tools);
    // Keep the compact layout mounted, but only the front editor owns completion.
    if !interactive {
        return frame;
    }
    wrap(frame, menu, editor, field, assets, decoder, cx)
}
#[core::prelude::v1::test]
fn prompt_layout() {
    let mut frame = prompt_frame(false);
    let padding = &frame.style().padding;
    assert_eq!(padding.left, div().pl(px(10.)).style().padding.left);
    assert_eq!(padding.right, div().pr_0().style().padding.right);
    assert_eq!(THUMB_CLEARANCE, 2.);
    assert_eq!(
        slot_bounds().style().size.width,
        div().w_full().style().size.width
    );
    assert_eq!(
        prompt_tools().style().size.height,
        div().h(px(22.)).style().size.height
    );
    assert!(SOFT_WRAP);
}
#[core::prelude::v1::test]
fn prompt_enter_priority() {
    use EnterIntent::*;
    for expanded in [false, true] {
        for selected in [None, Some(2)] {
            assert_eq!(enter_intent(true, false, false, selected, expanded), Ignore);
            assert_eq!(enter_intent(true, true, false, selected, expanded), Ignore);
            assert_eq!(
                enter_intent(false, true, false, selected, expanded),
                Newline
            );
            assert_eq!(enter_intent(false, false, true, selected, expanded), Ignore);
        }
        assert_eq!(
            enter_intent(false, false, false, Some(2), expanded),
            Complete(2)
        );
    }
    assert_eq!(enter_intent(false, false, false, None, false), Submit);
    assert_eq!(enter_intent(false, false, false, None, true), Newline);
}
pub(super) fn preview(j: usize, a: &Asset, pic: Option<media::Media>) -> Stateful<Div> {
    let image = agent::thumbnail(pic.clone());
    let label = format!("图{} · {}", j + 1, a.name);
    let aspect = a.width.unwrap_or(1).max(1) as f32 / a.height.unwrap_or(1).max(1) as f32;
    div()
        .id(("preview-ref", j))
        .tooltip(move |_, cx| {
            cx.new(|_| Zoom(pic.clone(), label.clone(), aspect, false))
                .into()
        })
        .relative()
        .size_full()
        .child(image)
        .child(badge(j))
}

struct DocumentTip(String, String, String);
impl Render for DocumentTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        stack()
            .w(px(256.))
            .max_h(px(208.))
            .p_2()
            .gap_1()
            .rounded_xl()
            .shadow_lg()
            .bg(rgb(0x1c1e26))
            .overflow_hidden()
            .min_h_0()
            .min_w_0()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().truncate().child(self.0.clone()))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(0x93d7ff))
                    .child(self.1.clone()),
            )
            .child(div().text_xs().child(self.2.clone()))
    }
}
fn cover(pic: Option<media::Media>, video: bool) -> Div {
    if video && !matches!(&pic, Some(media::Media::Picture(_))) {
        bar()
            .size_full()
            .justify_center()
            .child(icon("video").size(px(18.)))
    } else {
        agent::thumbnail(pic)
    }
}

fn video_label(a: &Asset) -> String {
    let format = a.format.to_uppercase();
    a.duration_sec.map_or_else(
        || format.clone(),
        |t| format!("{format} · {}", video::format_ts(t)),
    )
}

pub(super) fn attachment_row(
    d: Stateful<Div>,
    a: &Arc<Asset>,
    picker: bool,
    decoder: &mut Decoder,
) -> Stateful<Div> {
    if a.file_type != "video" {
        return document_row(d, a, picker);
    }
    let pic = a
        .cover_path
        .as_ref()
        .and_then(|_| thumbnail(decoder, a, &media::Effects::default()));
    let name = div().min_w_0().truncate().child(a.name.clone());
    let label = div()
        .text_xs()
        .truncate()
        .text_color(rgb(0x93d7ff))
        .child(video_label(a));
    let d = d
        .flex()
        .items_center()
        .gap_1()
        .px_1()
        .w_full()
        .h(px(if picker { 52. } else { COMPACT }))
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .rounded_lg()
        .bg(rgb(0x252832))
        .hover(|d| d.bg(rgb(0x333945)))
        .child(
            div()
                .flex_shrink_0()
                .w(px(if picker { 48. } else { 36. }))
                .h(px(36.))
                .child(cover(pic.clone(), true)),
        );
    let d = if picker {
        d.pr_3().child(name.flex_1()).child(label.flex_shrink_0())
    } else {
        d.child(
            stack()
                .flex_1()
                .min_w_0()
                .text_xs()
                .child(name.pr_3())
                .child(label),
        )
    };
    row_preview(d, a, pic)
}

fn document_row(d: Stateful<Div>, a: &Asset, picker: bool) -> Stateful<Div> {
    let note = a.file_type == "note";
    let title = a.name.clone();
    let format = a.format.clone();
    let path = a.abs_path.clone();
    let preview = a.note.clone();
    let label = div()
        .text_xs()
        .text_color(rgb(0x93d7ff))
        .truncate()
        .child(format.clone());
    let name = div().min_w_0().truncate().child(title.clone());
    let d = d
        .flex()
        .items_center()
        .gap_1()
        .px_2()
        .w_full()
        .h(px(if picker { 52. } else { COMPACT }))
        .overflow_hidden()
        .min_h_0()
        .min_w_0()
        .rounded_lg()
        .bg(rgb(0x252832))
        .hover(|d| d.bg(rgb(0x333945)))
        .child(
            icon(if note { "note" } else { "doc" })
                .size(px(17.))
                .flex_shrink_0(),
        );
    let d = if picker {
        d.child(name.flex_1()).child(label)
    } else {
        d.child(
            stack()
                .flex_1()
                .min_w_0()
                .pr_2()
                .text_xs()
                .child(name)
                .child(label),
        )
    };
    d.tooltip(move |_, cx| {
        cx.new(|cx: &mut Context<DocumentTip>| {
            if !note {
                let path = path.clone();
                cx.spawn(async move |view, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            folio_core::documents::extract_for_ai(std::path::Path::new(&path), 160)
                        })
                        .await;
                    let _ = view.update(cx, |tip, cx| {
                        match result {
                            Ok(doc) => {
                                tip.1.push_str(&format!(" · {} 字", doc.total_chars));
                                tip.2 = if doc.scanned_pdf {
                                    format!("扫描版 PDF · {} 页", doc.page_count)
                                } else {
                                    doc.text.chars().take(160).collect()
                                };
                            }
                            Err(e) => tip.2 = e,
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            DocumentTip(
                title.clone(),
                format.clone(),
                if note {
                    preview.clone()
                } else {
                    "正在读取…".into()
                },
            )
        })
        .into()
    })
}

pub(crate) fn editor_mask(
    cx: &Context<Studio>,
    close: fn(&mut Studio, &mut Window, &mut Context<Studio>),
) -> Div {
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .min_w_0()
        .min_h_0()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, _, w, cx| {
                cx.stop_propagation();
                close(s, w, cx);
                cx.notify();
            }),
        )
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x000000c8))
        .occlude()
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
}
pub(crate) fn editor_card() -> Div {
    stack()
        .overflow_hidden()
        .min_w_0()
        .min_h_0()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .w(px(680.))
        .max_w_full()
        .h(px(440.))
        .max_h_full()
        .p_4()
        .gap_3()
        .rounded_2xl()
        .bg(rgb(0x1c1e26))
}
pub(crate) fn note_frame(field: &Entity<InputState>, expanded: bool, cx: &Context<Studio>) -> Div {
    let input = text_slot(field);
    let field = field.clone();
    let tools = prompt_tools()
        .child(copy_control(
            if expanded {
                "note-copy-expanded"
            } else {
                "note-copy"
            },
            "复制备注",
            "已复制",
            move |cx| field.read(cx).value().to_string(),
            cx,
        ))
        .child(
            button(
                if expanded {
                    "note-restore"
                } else {
                    "note-full"
                },
                "",
                cx,
                |s, w, cx| s.toggle_notes(w, cx),
            )
            .size(px(TOOL_SIDE))
            .px_0()
            .justify_center()
            .child(icon(if expanded { "restore" } else { "expand-output" }))
            .tooltip(move |w, cx| {
                gpui_component::tooltip::Tooltip::new(if expanded {
                    "收起"
                } else {
                    "浮起编辑"
                })
                .build(w, cx)
            }),
        );
    prompt_frame(expanded)
        .when(expanded, |d| d.flex_1().text_lg())
        .when(!expanded, |d| d.h(px(108.)).text_sm().flex_shrink_0())
        .child(input)
        .child(tools)
}
