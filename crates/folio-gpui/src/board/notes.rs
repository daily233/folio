use super::*;
use note_hud::Menu;
use serde::{Deserialize, Serialize};
const TEXT: &[(u32, &str)] = &[
    (0xffffff, "纯白"),
    (0xcbd5e1, "雾灰"),
    (0x1e1e24, "炭黑"),
    (0x302821, "深棕墨"),
    (0xffca54, "暖金"),
    (0xfb923c, "琥珀橙"),
    (0xff7a7a, "珊瑚红"),
    (0xf472b6, "玫瑰粉"),
    (0xc084fc, "柔紫"),
    (0x38bdf8, "天青"),
    (0x2dd4bf, "薄荷青"),
    (0x4ade80, "嫩绿"),
];
const BACK: &[(u32, &str)] = &[
    (0, "透明无底"),
    (0x2a2b36ff, "深炭灰"),
    (0x253759ff, "深海蓝"),
    (0x353876ff, "靛紫蓝"),
    (0x145349ff, "深墨绿"),
    (0x7c2d46ff, "酒红"),
    (0x5b3385ff, "暗紫"),
    (0xf5f3eeff, "米白纸"),
    (0xffdf91ff, "经典暖黄"),
    (0xffd0b5ff, "蜜桃杏"),
    (0xfbcfe8ff, "樱花粉"),
    (0xddd6feff, "薰衣草"),
    (0xbae6fdff, "冰天蓝"),
    (0xbbf7d0ff, "薄荷纸"),
];
fn color_name(colors: &[(u32, &'static str)], value: u32) -> &'static str {
    colors
        .iter()
        .find(|c| c.0 == value)
        .map_or("自定义", |c| c.1)
}
const FONTS: [(&str, &str); 7] = [
    ("雅黑", "Microsoft YaHei"),
    ("黑体", "SimHei"),
    ("宋体", "SimSun"),
    ("楷体", "KaiTi"),
    ("仿宋", "FangSong"),
    ("等线", "DengXian"),
    ("等宽", "Consolas"),
];
pub(super) fn default_json() -> String {
    serde_json::to_string(&Style::default()).expect("serializable note style")
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default = "legacy_style")]
struct Style {
    font_family: String,
    font_size: u8,
    text_color: u32,
    bg_color: u32,
    bold: bool,
    align: u8,
    #[serde(default)]
    fixed_width: bool,
}
fn legacy_style() -> Style {
    Style {
        font_family: "Segoe UI".into(),
        text_color: 0x302821,
        bg_color: 0xffdf91ff,
        ..Style::default()
    }
}
impl Default for Style {
    fn default() -> Self {
        Self {
            font_family: FONTS[0].1.into(),
            font_size: 17,
            text_color: 0xffffff,
            bg_color: 0x00000000,
            bold: false,
            align: 0,
            fixed_width: false,
        }
    }
}
impl Style {
    fn parse(raw: Option<&str>) -> Self {
        let mut s: Self = raw
            .and_then(|v| serde_json::from_str(v).ok())
            .unwrap_or_default();
        s.font_size = s.font_size.clamp(11, 48);
        s.align = s.align.min(2);
        s
    }
    fn format<T: Styled + gpui::prelude::FluentBuilder>(&self, d: T, k: f64) -> T {
        let size = px((self.font_size as f32 * k as f32).clamp(1., 512.));
        d.font_family(self.font_family.clone())
            .text_size(size)
            .line_height(size * LEADING)
            .text_color(rgb(self.text_color))
            .font_weight(if self.bold {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            })
            .when(self.align == 1, |v| v.text_center())
            .when(self.align == 2, |v| v.text_right())
    }
}
const LEADING: f32 = 1.35;
fn padding(width: f64, height: f64) -> f64 {
    8_f64.min(width.min(height) * 0.2)
}
// gpui-component 0.5.1: TextElement subtracts RIGHT_MARGIN, while
// render_editor extends the absolute scrollbar into the right padding.
const INPUT_MARGIN: f32 = 10.;
const SCROLLBAR_GUTTER: f32 = 16.;
fn minimum_width(size: f32, k: f64) -> f64 {
    (16. + (size as f64 + 5.) / k).ceil()
}
fn wrap_width(width: f64, k: f64) -> f32 {
    (((width - 16.) * k) as f32 - 2.).floor().max(1.)
}
fn editor_width(display: Pixels) -> Pixels {
    display + px(INPUT_MARGIN + SCROLLBAR_GUTTER)
}
fn visual_rows(text: &str, mut wraps: impl FnMut(&str) -> usize) -> usize {
    text.split('\n').map(|line| 1 + wraps(line)).sum()
}
pub(super) const EMPTY_SIZE: (f64, f64) = (92., 42.);
const AUTO_MAX: f64 = 320.;

fn auto_width(text: &str, measure: impl FnOnce(&str) -> f64) -> f64 {
    if text.is_empty() {
        return EMPTY_SIZE.0;
    }
    if text.contains('\n') {
        return AUTO_MAX;
    }
    (measure(text) + 24.).ceil().clamp(64., AUTO_MAX)
}
fn fit_width(i: &mut BoardItem, fixed: bool, measure: impl FnOnce(&str) -> f64) {
    if !fixed {
        let next = auto_width(&i.note_text, measure);
        if (i.width - next).abs() > 1. || i.width > AUTO_MAX || i.width < 64. {
            i.width = next;
        }
    }
}
fn content_height(rows: usize, size: f32, k: f64) -> f64 {
    let line = (size * LEADING).ceil().max(1.);
    (16. + (rows.max(1) as f64 * line as f64 + 3.) / k)
        .ceil()
        .max(EMPTY_SIZE.1)
}
fn fit_height(i: &mut BoardItem, rows: usize, size: f32, k: f64) {
    let next = content_height(rows, size, k);
    if next > i.height || (i.height - next) * k > 1. {
        i.height = next;
    }
}

// Background preparation and off-screen storyboard snapshots have no GPUI window.
pub(super) fn initial_size(text: &str) -> (f64, f64) {
    let measure = |line: &str| {
        line.chars()
            .map(|c| if c.is_ascii() { 10. } else { 18. })
            .sum::<f64>()
    };
    let width = auto_width(text, measure);
    let rows = visual_rows(text, |line| {
        ((measure(line) / wrap_width(width, 1.) as f64).ceil() as usize).saturating_sub(1)
    });
    (width, content_height(rows, 17., 1.))
}

pub(super) fn fix_width(i: &mut BoardItem) {
    let mut style = Style::parse(i.crop_json.as_deref());
    if !style.fixed_width {
        style.fixed_width = true;
        i.crop_json = Some(serde_json::to_string(&style).expect("serializable note style"));
    }
}
fn template(raw: Option<&str>) -> String {
    let mut style = Style::parse(raw);
    style.fixed_width = false;
    serde_json::to_string(&style).expect("serializable note style")
}
pub(super) fn inherit(i: &mut BoardItem, raw: Option<&str>) {
    if i.kind == "note" {
        i.crop_json = Some(template(raw));
    }
}

pub(super) fn fit(i: &mut BoardItem, k: f64, w: Option<&Window>, cx: &App) {
    fit_layout(i, k, w, cx, false)
}

fn grow_width(current: f64, needed: f64) -> f64 {
    if needed > current {
        (needed + 24.).min(AUTO_MAX).max(current)
    } else {
        current
    }
}

pub(super) fn fit_layout(i: &mut BoardItem, k: f64, w: Option<&Window>, cx: &App, typing: bool) {
    if i.kind != "note" {
        return;
    }
    let s = Style::parse(i.crop_json.as_deref());
    let size = (s.font_size as f32 * k as f32).clamp(1., 512.);
    let mut style = w.map(Window::text_style).unwrap_or_default();
    style.font_family = s.font_family.into();
    style.font_weight = if s.bold {
        FontWeight::BOLD
    } else {
        FontWeight::NORMAL
    };
    let previous = i.width;
    let mut measured = None;
    fit_width(i, s.fixed_width, |text| {
        let advance = if let Some(w) = w {
            f32::from(
                w.text_system()
                    .layout_line(text, px(size), &[style.to_run(text.len())], None)
                    .width,
            )
        } else {
            let system = cx.text_system();
            let font = system.resolve_font(&style.font());
            text.chars()
                .map(|c| {
                    system
                        .advance(font, px(size), c)
                        .map_or(size, |a| f32::from(a.width))
                })
                .sum::<f32>()
        };
        measured = Some(advance);
        advance as f64 / k
    });
    if typing && !s.fixed_width {
        i.width = grow_width(previous, i.width);
    }
    i.width = i.width.max(minimum_width(size, k));
    if typing && measured.is_some_and(|advance| advance + 2. <= wrap_width(i.width, k)) {
        fit_height(i, 1, size, k);
        return;
    }
    let width = px(wrap_width(i.width, k));
    // InputState counts rows with LineWrapper, while painting shapes WrappedLines.
    let mut wrapper = cx.text_system().line_wrapper(style.font(), px(size));
    let mut rows = visual_rows(&i.note_text, |line| {
        wrapper
            .wrap_line(&[LineFragment::text(line)], width)
            .count()
    });
    if let Some(w) = w
        && let Ok(lines) = w.text_system().shape_text(
            i.note_text.clone().into(),
            px(size),
            &[style.to_run(i.note_text.len())],
            Some(width),
            None,
        )
    {
        rows = rows.max(lines.iter().map(|l| 1 + l.wrap_boundaries.len()).sum());
    }
    fit_height(i, rows, size, k);
}

pub(super) fn card(
    card: Div,
    i: &BoardItem,
    editor: Option<&Entity<InputState>>,
    hud: &note_hud::Hud,
    window: &Window,
    k: f64,
) -> (Div, bool) {
    let mut style = Style::parse(i.crop_json.as_deref());
    (style.text_color, style.bg_color) = hud.preview(&i.id, style.text_color, style.bg_color);
    let size = (style.font_size as f32 * k as f32).clamp(1., 512.);
    let width = px(wrap_width(i.width.max(minimum_width(size, k)), k));
    let column = style
        .format(div(), k)
        .relative()
        .w(width + px(2.))
        .h_full()
        .flex_shrink_0()
        .overflow_hidden()
        .min_w_0()
        .min_h_0();
    let column = if let Some(input) = editor {
        let paste = input.clone();
        // Component 0.5.1 paints ShapedLine at the editor origin. For an aligned
        // single line, move the input and its hit testing together with the glyphs.
        let offset = if style.align != 0 && !i.note_text.contains('\n') {
            let mut text = window.text_style();
            text.font_family = style.font_family.clone().into();
            text.font_weight = if style.bold {
                FontWeight::BOLD
            } else {
                FontWeight::NORMAL
            };
            let advance = window
                .text_system()
                .layout_line(
                    &i.note_text,
                    px(size),
                    &[text.to_run(i.note_text.len())],
                    None,
                )
                .width;
            (width - advance).max(px(0.)) * if style.align == 1 { 0.5 } else { 1. }
        } else {
            px(0.)
        };
        // Input subtracts RIGHT_MARGIN for wrapping. Keep the caret inside
        // the clip and the vertical scrollbar outside it. An extra line
        // below the clip absorbs cursor tracking during a wrap transition.
        let height = px((i.height * k) as f32 + (size * LEADING).ceil() + 4.);
        column
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .capture_action(move |_: &gpui_component::input::Paste, w, cx| {
                // Built-in paste also calls scroll_to against the previous layout.
                // replace uses the same selection-aware edit without that scroll.
                cx.stop_propagation();
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    paste.update(cx, |state, cx| state.replace(text, w, cx));
                }
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left(offset)
                    .w(editor_width(width))
                    .h(height)
                    .child(
                        style.format(
                            Input::new(input)
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false)
                                .p_0()
                                .pr(px(SCROLLBAR_GUTTER))
                                .size_full()
                                .h_full(),
                            k,
                        ),
                    ),
            )
    } else {
        column.child(
            style
                .format(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .w(width)
                        .min_w_0()
                        .whitespace_normal(),
                    k,
                )
                .child(i.note_text.clone()),
        )
    };
    let card = card
        .bg(rgba(style.bg_color))
        .overflow_hidden()
        .p(px((padding(i.width, i.height) * k) as f32))
        .child(column);
    (card, style.bg_color & 0xff == 0)
}
impl Studio {
    pub(super) fn start_note(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.board.current().filter(|i| i.kind == "note") else {
            return;
        };
        let text = i.note_text.clone();
        self.board.editing = Some(i.id.clone());
        self.board.ink.tool = Tool::Off;
        self.board.grading = None;
        self.board.drag = None;
        self.note_input.update(cx, |state, cx| {
            state.set_value(text, w, cx);
            state.focus(w, cx);
            use gpui_component::input::RopeExt;
            let end = state.text().offset_to_position(state.text().len());
            state.set_cursor_position(end, w, cx);
        });
    }
    // set_soft_wrap also clears scroll_handle.x without touching the
    // selection, undo history or marked range. AutoGrow and the oversized
    // viewport keep the vertical scroll range empty during paint.
    pub(crate) fn reset_note_scroll(&self, w: &mut Window, cx: &mut Context<Self>) {
        if self.board.editing.is_some() {
            self.note_input
                .update(cx, |state, cx| state.set_soft_wrap(true, w, cx));
        }
    }
    pub(crate) fn finish_note(&mut self) {
        self.board.note_popup.dismiss();
        if self.board.editing.take().is_some() {
            self.save_board()
        }
    }
    pub(crate) fn note_changed(&mut self, text: String, w: &Window, cx: &App) {
        if let Some(id) = &self.board.editing
            && let Some(i) = self
                .board
                .active
                .as_mut()
                .and_then(|b| b.items.iter_mut().find(|i| i.id == *id))
        {
            if i.note_text == text {
                return;
            }
            i.note_text = text;
            fit_layout(i, self.board.view.k, Some(w), cx, true);
        }
    }
}
#[derive(Clone, Copy)]
enum Format {
    Font(usize),
    Size(i8),
    Bold,
    Align(u8),
    Background(u32),
    Text(u32),
}
impl Format {
    fn apply(self, s: &mut Style) {
        match self {
            Self::Font(n) => s.font_family = FONTS[n].1.into(),
            Self::Size(step) => s.font_size = s.font_size.saturating_add_signed(step).clamp(11, 48),
            Self::Bold => s.bold = !s.bold,
            Self::Align(align) => s.align = align,
            Self::Background(c) => {
                s.text_color = note_hud::adapt_text(s.text_color, c);
                s.bg_color = c;
            }
            Self::Text(c) => s.text_color = c,
        }
    }
}
impl CanvasState {
    fn format_note(&mut self, edit: Format) {
        self.note_popup.dismiss();
        if let Some(item) = self.current_mut().filter(|i| i.kind == "note") {
            let mut style = Style::parse(item.crop_json.as_deref());
            edit.apply(&mut style);
            item.crop_json = serde_json::to_string(&style).ok();
        }
    }
}
pub(super) fn toolbar(area: Div, i: &BoardItem, st: &CanvasState, cx: &Context<Studio>) -> Div {
    let style = Style::parse(i.crop_json.as_deref());
    let index = FONTS.iter().position(|f| f.1 == style.font_family);
    // Apply commands on mouse-down without moving focus out of the multiline editor.
    let change = |id: usize, edit: Format| {
        bar()
            .id(("note-fmt", id))
            .flex_shrink_0()
            .justify_center()
            .rounded_md()
            .size(px(26.))
            .cursor_pointer()
            .hover(|v| v.bg(rgb(0x353744)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    w.prevent_default();
                    s.board.format_note(edit);
                    s.reset_note_scroll(w, cx);
                    let k = s.board.view.k;
                    if let Some(i) = s.board.current_mut().filter(|i| i.kind == "note") {
                        fit(i, k, Some(w), cx);
                        s.note_style = Some(template(i.crop_json.as_deref()));
                        if let Some(raw) = &s.note_style
                            && s.tx.send(Command::NoteStyle(raw.clone())).is_err()
                        {
                            s.error("便签样式未能保存");
                        }
                    }
                    s.save_board();
                    cx.notify();
                }),
            )
    };
    let size = st.region.get().size;
    let width = f32::from(size.width).clamp(1., 355.);
    let height = f32::from(size.height);
    let x = (i.x * st.view.k + st.view.x) as f32;
    let y = (i.y * st.view.k + st.view.y) as f32;
    let left = x.clamp(0., (f32::from(size.width) - width).max(0.));
    let top = if y >= 52. {
        y - 52.
    } else {
        y + (i.height * st.view.k) as f32 + 6.
    };
    let top = top.clamp(0., (height - 48.).max(0.));
    let popup = st.note_popup.popup(&i.id);
    let trigger = |kind: Menu, key: &'static str| {
        let id = i.id.clone();
        hud::active(
            bar()
                .id(key)
                .flex_shrink_0()
                .cursor_pointer()
                .hover(|b| b.bg(rgb(0x353744)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, w, cx| {
                        w.prevent_default();
                        cx.stop_propagation();
                        s.board.note_popup.toggle(&id, kind);
                        s.board.font_scroll.set_offset(Point::default());
                        cx.notify();
                    }),
                ),
            popup.is_some_and(|p| p.kind == kind),
        )
    };
    let font = trigger(Menu::Font, "note-font")
        .w(px(66.))
        .h(px(30.))
        .rounded_lg()
        .child(index.map_or("原有", |n| FONTS[n].0))
        .child(icon("down").size(px(13.)));
    let stepper = hud::pill()
        .child(change(1, Format::Size(-1)).text_base().child("−"))
        .child(
            trigger(Menu::Size, "note-size")
                .font_family("Consolas")
                .text_center()
                .w(px(28.))
                .rounded_md()
                .py_0p5()
                .child(style.font_size.to_string()),
        )
        .child(change(2, Format::Size(1)).text_base().child("+"));
    let mut align = hud::pill();
    for (n, key) in ["align-left", "align-center-h", "align-right"]
        .into_iter()
        .enumerate()
    {
        align = align.child(hud::active(
            change(4 + n, Format::Align(n as u8)).child(icon(key)),
            style.align as usize == n,
        ));
    }
    let color_button = |bg: bool| {
        let (kind, key, label, colors, value) = if bg {
            (Menu::BgColor, "note-bg", "背景颜色", BACK, style.bg_color)
        } else {
            (
                Menu::TextColor,
                "note-text",
                "文字颜色",
                TEXT,
                style.text_color,
            )
        };
        let tip = format!("{label}：{}", color_name(colors, value));
        let color = if bg { value } else { value << 8 | 255 };
        let line = bar()
            .relative()
            .justify_center()
            .w(px(16.))
            .h(px(3.))
            .rounded_full()
            .bg(rgba(if color & 255 == 0 { 0x52525bff } else { color }))
            .when(color & 255 == 0, |b| {
                b.child(
                    icon("transparent")
                        .absolute()
                        .top(px(-4.))
                        .size(px(11.))
                        .text_color(rgb(0xfda4af)),
                )
            });
        trigger(kind, key)
            .w(px(30.))
            .h(px(28.))
            .flex_col()
            .gap(px(3.))
            .child(
                bar()
                    .h(px(13.))
                    .justify_center()
                    .when(bg, |b| b.child(icon("fill").size(px(13.))))
                    .when(!bg, |b| b.font_weight(FontWeight::BOLD).child("A")),
            )
            .child(line)
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
    };
    let tools = hud::toolbar("note-toolbar")
        .overflow_hidden()
        .min_h_0()
        .min_w_0()
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .w(px(width))
        .gap(px(3.))
        .px(px(4.))
        .child(font)
        .child(stepper)
        .child(hud::active(
            change(3, Format::Bold)
                .font_weight(FontWeight::BOLD)
                .child("B"),
            style.bold,
        ))
        .child(align)
        .child(
            hud::pill()
                .child(color_button(false))
                .child(color_button(true)),
        );
    let area = area.child(
        stack()
            .absolute()
            .left(px(left))
            .top(px(top))
            .max_w(px(width))
            .child(ui::horizontal(
                stack()
                    .overflow_hidden()
                    .min_h_0()
                    .min_w_0()
                    .max_w(px(width)),
                &st.note_bar,
                tools,
            )),
    );
    let Some(popup) = popup else { return area };
    let kind = popup.kind;
    let (desired_width, desired_height, offset) = match kind {
        Menu::Font => (116., 206., 0.),
        Menu::Size => (78., 206., 77.),
        Menu::TextColor => (186., 100., 169.),
        Menu::BgColor => (214., 148., 141.),
    };
    let menu_width = width.min(desired_width);
    let (menu_top, menu_height) = note_hud::menu_position(top, height, desired_height);
    let menu = stack()
        .absolute()
        .overflow_hidden()
        .min_h_0()
        .min_w_0()
        .occlude()
        .left(px(
            (left + offset).min((f32::from(size.width) - menu_width).max(0.))
        ))
        .top(px(menu_top))
        .w(px(menu_width))
        .h(px(menu_height))
        .p_1()
        .rounded_lg()
        .shadow_2xl()
        .bg(rgb(0x1e1f27))
        .border_1()
        .border_color(rgba(0xffffff1a))
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(cx.listener(|s, e: &MouseDownEvent, _, cx| {
            // Capture runs before trigger mouse-down. Let triggers toggle their own menu.
            if !s.board.note_bar.bounds().contains(&e.position) {
                s.board.note_popup.dismiss();
                cx.notify();
            }
        }))
        .on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation()
        });
    let mut rows = stack()
        .id("note-popup-list")
        .overflow_hidden()
        .min_h_0()
        .min_w_0();
    match kind {
        Menu::Font | Menu::Size => {
            for (n, size) in [12, 14, 17, 20, 24, 32, 40].into_iter().enumerate() {
                let (label, family) = FONTS[n];
                let (edit, active, title) = if kind == Menu::Font {
                    (
                        Format::Font(n),
                        index == Some(n),
                        div().font_family(family).child(label),
                    )
                } else {
                    (
                        Format::Size(size - style.font_size as i8),
                        size == style.font_size as i8,
                        div().child(size.to_string()),
                    )
                };
                rows = rows.child(
                    hud::active(change(30 + n, edit), active)
                        .w_full()
                        .h(px(28.))
                        .px_2()
                        .justify_between()
                        .child(title)
                        .when(active, |b| {
                            b.child(div().text_color(rgb(0x7dd3fc)).child("✓"))
                        }),
                );
            }
        }
        Menu::TextColor | Menu::BgColor => {
            let bg = kind == Menu::BgColor;
            let (title, colors, current, cols) = if bg {
                ("便签背景", BACK, style.bg_color, 7)
            } else {
                ("文字颜色", TEXT, style.text_color, 6)
            };
            rows = rows.text_xs().gap_1().child(
                bar()
                    .h(px(22.))
                    .flex_shrink_0()
                    .px_1()
                    .justify_between()
                    .child(title)
                    .child(
                        div()
                            .text_color(rgb(0xcbd5e1))
                            .child(color_name(colors, popup.hover.unwrap_or(current))),
                    ),
            );
            for (r, group) in colors.chunks(cols).enumerate() {
                if bg {
                    rows = rows.child(
                        div()
                            .px_1()
                            .h(px(18.))
                            .flex_shrink_0()
                            .text_color(rgb(0x9ca3af))
                            .child(["无底 / 深色卡片", "浅色便签纸"][r]),
                    );
                }
                let mut row = bar().flex_shrink_0().justify_between().gap_0().flex_wrap();
                for (n, &(color, _)) in group.iter().enumerate() {
                    let id = i.id.clone();
                    let edit = if bg {
                        Format::Background(color)
                    } else {
                        Format::Text(color)
                    };
                    let button = change(40 + r * cols + n, edit).on_hover(cx.listener(
                        move |s, over: &bool, _, cx| {
                            s.board.note_popup.hover(&id, kind, color, *over);
                            cx.notify();
                        },
                    ));
                    let selected = current == color;
                    row = row.child(if bg {
                        button
                            .rounded_md()
                            .border_1()
                            .border_color(rgba(if selected { 0x7dd3fcff } else { 0 }))
                            .child(
                                bar()
                                    .justify_center()
                                    .size(px(20.))
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgba(0xffffff40))
                                    .bg(rgba(color))
                                    .when(color == 0, |b| {
                                        b.child(
                                            icon("transparent")
                                                .size(px(16.))
                                                .text_color(rgb(0xfb7185)),
                                        )
                                    }),
                            )
                    } else {
                        hud::swatch(button, color << 8 | 255, selected).size(px(26.))
                    });
                }
                rows = rows.child(row);
            }
        }
    }
    area.child(menu.child(ui::vertical(
        stack().h(px((menu_height - 10.).max(0.))),
        &st.font_scroll,
        rows,
    )))
}

#[core::prelude::v1::test]
fn inherited_style_roundtrip() {
    let mut style = Style::default();
    for edit in [
        Format::Background(0x353876ff),
        Format::Text(0xff8080),
        Format::Font(6),
        Format::Size(4),
        Format::Bold,
        Format::Align(2),
    ] {
        edit.apply(&mut style);
    }
    let bytes = serde_json::to_vec(&serde_json::json!({"noteStyle":style})).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let mut note = external::item("note", String::new(), 200., 100.);
    inherit(&mut note, Some(&saved["noteStyle"].to_string()));
    assert_eq!(Style::parse(note.crop_json.as_deref()), style);
    inherit(&mut note, None);
    assert_eq!(note.crop_json, Some(default_json()));
}
#[core::prelude::v1::test]
fn narrow_layout_converges() {
    for k in [0.125, 0.75, 1., 2.5] {
        for size in [17., 48.] {
            let width = minimum_width(size, k);
            assert!(wrap_width(width, k) >= size + 2.);
            assert_eq!(wrap_width(320., 1.), wrap_width(320.49, 1.));
        }
    }
    let mut i = external::item("note", "镜".into(), 320., 42.);
    for n in 0..20 {
        fit_width(&mut i, false, |_| 295. + (n % 2) as f64);
        fit_height(&mut i, 3, 17., 1.);
        assert_eq!((i.width, i.height), (320., 88.));
    }
}
#[core::prelude::v1::test]
fn compact_notes_and_manual_width() {
    let mut note = external::item("note", String::new(), 92., 42.);
    note.x = 23.;
    note.y = -19.;
    assert_eq!(initial_size(""), EMPTY_SIZE);
    assert_eq!(initial_size("镜1").0, 64.);
    assert!(initial_size("构图参考").0 < 110.);
    assert_eq!(initial_size("a\nb").0, 320.);
    assert_eq!(visual_rows("a\n\n", |_| 0), 3);
    let text = "中文换行🙂ASCII".repeat(20);
    note.note_text = text.clone();
    fit_width(&mut note, false, |_| 900.);
    assert_eq!(note.width, 320.);
    note.note_text = "镜1".into();
    fit_width(&mut note, false, |_| 27.);
    assert_eq!(note.width, 64.);
    let (w, h) = initial_size(&text);
    assert_eq!(w, 320.);
    assert!(h > 200.);
    fit_height(&mut note, 10, 17., 1.);
    let tall = note.height;
    fit_height(&mut note, 10, 28., 1.);
    assert!(note.height > tall);
    fit_height(&mut note, 1, 17., 1.);
    assert_eq!(note.height, 42.);
    assert_eq!((note.x, note.y), (23., -19.));
    assert!(!Style::parse(Some(r#"{"bold":true}"#)).fixed_width);
    resize(&mut note, 278., 0., 1, 0);
    assert!(Style::parse(note.crop_json.as_deref()).fixed_width);
    let width = note.width;
    assert_eq!(width, 342.);
    let fixed = Style::parse(note.crop_json.as_deref()).fixed_width;
    fit_width(&mut note, fixed, |_| {
        panic!("manual width should skip measurement")
    });
    fit_height(&mut note, 8, 17., 1.);
    fit_height(&mut note, 1, 17., 1.);
    assert_eq!((note.width, note.height, note.y), (width, 42., -19.));
    let saved = template(note.crop_json.as_deref());
    assert!(!Style::parse(Some(&saved)).fixed_width);
    let mut next = external::item("note", String::new(), 92., 42.);
    inherit(&mut next, note.crop_json.as_deref());
    assert!(!Style::parse(next.crop_json.as_deref()).fixed_width);
}
#[core::prelude::v1::test]
fn toolbar_styles_and_dismissal() {
    let mut style = Style::default();
    for (n, (_, family)) in FONTS.into_iter().enumerate() {
        Format::Font(n).apply(&mut style);
        assert_eq!(style.font_family, family);
    }
    Format::Size(-1).apply(&mut style);
    assert_eq!(style.font_size, 16);
    Format::Align(2).apply(&mut style);
    Format::Background(0).apply(&mut style);
    assert_eq!(
        (style.align, style.bg_color, style.text_color),
        (2, 0, 0xffffff)
    );
    let mut st = CanvasState {
        editing: Some("id".into()),
        ..Default::default()
    };
    st.active = Some(Board {
        nodes: vec![],
        edges: vec![],
        groups: vec![],
        recipes: vec![],
        annotations: Default::default(),
        defaults: Default::default(),
        id: "board".into(),
        name: "".into(),
        viewport_json: "".into(),
        global_grayscale: false,
        items: vec![
            serde_json::from_value(json!({
                "id":"id","kind":"note","x":1,"y":2,"width":160,"height":120,"z_index":0,
                "flip_x":false,"grayscale":false,"note_text":"first\nsecond"
            }))
            .unwrap(),
        ],
    });
    st.selected.current = Some("id".into());
    st.note_popup.toggle("id", Menu::Font);
    st.format_note(Format::Font(6));
    let note = st.current().unwrap();
    assert_eq!(
        Style::parse(note.crop_json.as_deref()).font_family,
        "Consolas"
    );
    assert_eq!(note.note_text, "first\nsecond");
    assert!(st.note_popup.popup("id").is_none());
    assert_eq!(st.editing.as_deref(), Some("id"));
}
#[core::prelude::v1::test]
fn note_styles() {
    let fresh = Style::parse(Some(&default_json()));
    assert_eq!(
        (fresh.bg_color, fresh.text_color, fresh.font_family.as_str()),
        (0, 0xffffff, "Microsoft YaHei")
    );
    assert_eq!(
        FONTS.map(|f| f.0),
        ["雅黑", "黑体", "宋体", "楷体", "仿宋", "等线", "等宽"]
    );
    assert_eq!(
        FONTS.map(|f| f.1),
        [
            "Microsoft YaHei",
            "SimHei",
            "SimSun",
            "KaiTi",
            "FangSong",
            "DengXian",
            "Consolas"
        ]
    );
    let mut note = external::item("note", String::new(), 32., 32.);
    assert!(
        raster(&note, 32, 32, 1., &mut None)
            .pixels()
            .all(|p| p[3] == 0)
    );
    note.crop_json = Some(r#"{"font_family":"Georgia","bg_color":255,"text_color":42}"#.into());
    let old = Style::parse(note.crop_json.as_deref());
    assert_eq!(
        (old.font_family.as_str(), old.bg_color, old.text_color),
        ("Georgia", 255, 42)
    );
    assert_eq!(
        raster(&note, 32, 32, 1., &mut None).get_pixel(0, 0).0,
        [48, 48, 56, 255]
    );
    assert_eq!(Style::parse(None), Style::default());
    let s = Style::parse(Some(
        r#"{"font_family":"Consolas","font_size":99,"align":2,"bold":true,"bg_color":0}"#,
    ));
    assert_eq!(s.font_size, 48);
    assert_eq!(s.bg_color, 0);
    assert!(s.bold);
    assert_eq!(Style::parse(Some(&serde_json::to_string(&s).unwrap())), s);
    assert_eq!(Style::parse(Some(r#"{"font_size":2}"#)).font_size, 11)
}

pub(super) fn raster(
    i: &BoardItem,
    w: u32,
    h: u32,
    k: f64,
    fonts: &mut Option<cosmic_text::FontSystem>,
) -> image::RgbaImage {
    use cosmic_text::{Align, Attrs, Buffer, Color, Family, Metrics, Shaping, SwashCache, Weight};
    use image::{Pixel, Rgba, RgbaImage};
    let s = Style::parse(i.crop_json.as_deref());
    let mut img = RgbaImage::from_fn(w, h, |x, y| {
        if s.bg_color & 0xff != 0 && (x == 0 || y == 0 || x == w - 1 || y == h - 1) {
            Rgba([48, 48, 56, 255])
        } else {
            Rgba(s.bg_color.to_be_bytes())
        }
    });
    if i.note_text.is_empty() {
        return img;
    }
    let fonts = fonts.get_or_insert_with(cosmic_text::FontSystem::new);
    let size = (s.font_size as f64 * k).clamp(1., h as f64) as f32;
    let pad = (8. * k).round() as u32;
    let mut buf = Buffer::new(fonts, Metrics::new(size, size * LEADING));
    buf.set_size(
        fonts,
        Some(w.saturating_sub(2 * pad).max(1) as f32),
        Some(h as f32),
    );
    let attrs = Attrs::new()
        .family(Family::Name(&s.font_family))
        .weight(if s.bold { Weight::BOLD } else { Weight::NORMAL });
    buf.set_text(fonts, &i.note_text, &attrs, Shaping::Advanced);
    for line in &mut buf.lines {
        line.set_align(match s.align {
            1 => Some(Align::Center),
            2 => Some(Align::Right),
            _ => None,
        });
    }
    buf.shape_until_scroll(fonts, false);
    let [_, r, g, b] = s.text_color.to_be_bytes();
    buf.draw(
        fonts,
        &mut SwashCache::new(),
        Color::rgb(r, g, b),
        |x, y, width, height, color| {
            for v in y..y + height as i32 {
                for u in x..x + width as i32 {
                    if let Some(p) =
                        img.get_pixel_mut_checked((u + pad as i32) as u32, (v + pad as i32) as u32)
                    {
                        p.blend(&Rgba(color.as_rgba()));
                    }
                }
            }
        },
    );
    img
}

#[core::prelude::v1::test]
fn first_line_grows_in_steps() {
    let mut width = 92.;
    for needed in [64., 92., 93., 98., 104., 94.] {
        width = grow_width(width, needed);
        assert!(width >= needed);
    }
    assert_eq!(width, 117.);
    assert_eq!(grow_width(width, 316.), AUTO_MAX);
}
#[core::prelude::v1::test]
fn editor_matches_display_width_and_unicode_end() {
    use gpui_component::input::{Rope, RopeExt};
    for k in [0.25, 1., 3.] {
        let display = wrap_width(190., k);
        let editor = f32::from(editor_width(px(display)));
        assert_eq!(editor - SCROLLBAR_GUTTER - INPUT_MARGIN, display);
    }
    for text in ["", "a\n镜🙂", "abc\n"] {
        let rope = Rope::from(text);
        assert_eq!(
            rope.position_to_offset(&rope.offset_to_position(text.len())),
            text.len()
        );
    }
}
