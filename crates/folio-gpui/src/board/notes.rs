use super::*;
use serde::{Deserialize, Serialize};
const BACK: [u32; 7] = [
    0xffdf91ff, 0x30303aff, 0x353876ff, 0x126052ff, 0x863751ff, 0x643a92ff, 0x00000000,
];
const TEXT: [u32; 5] = [0x302821, 0xffffff, 0xffca54, 0xff8080, 0x74d5ff];
const FONTS: [(&str, &str); 4] = [
    ("无衬线", "Segoe UI"),
    ("Serif", "Georgia"),
    ("等宽", "Consolas"),
    ("雅黑", "Microsoft YaHei"),
];
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
struct Style {
    font_family: String,
    font_size: u8,
    text_color: u32,
    bg_color: u32,
    bold: bool,
    align: u8,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            font_family: FONTS[0].1.into(),
            font_size: 17,
            text_color: TEXT[0],
            bg_color: BACK[0],
            bold: false,
            align: 0,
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
            .line_height(size * 1.35)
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
pub(super) fn card(card: Div, i: &BoardItem, editor: Option<&Entity<InputState>>, k: f64) -> Div {
    let style = Style::parse(i.crop_json.as_deref());
    let card = card
        .bg(rgba(style.bg_color))
        .p(px((8. * k).min(i.width.min(i.height) * k * 0.2) as f32));
    if let Some(input) = editor {
        card.child(style.format(Input::new(input).appearance(false).p_0().size_full(), k))
    } else {
        style
            .format(card, k)
            .whitespace_normal()
            .child(i.note_text.clone())
    }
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
            state.focus(w, cx)
        });
    }
    pub(crate) fn finish_note(&mut self) {
        self.board.font_menu = None;
        if self.board.editing.take().is_some() {
            self.save_board()
        }
    }
    pub(crate) fn note_changed(&mut self, text: String) {
        if let Some(id) = &self.board.editing
            && let Some(i) = self
                .board
                .active
                .as_mut()
                .and_then(|b| b.items.iter_mut().find(|i| i.id == *id))
        {
            i.note_text = text;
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
                if s.text_color == TEXT[0] && c != BACK[0] {
                    s.text_color = TEXT[1]
                } else if s.text_color == TEXT[1] && c == BACK[0] {
                    s.text_color = TEXT[0]
                }
                s.bg_color = c;
            }
            Self::Text(c) => s.text_color = c,
        }
    }
}
impl CanvasState {
    fn format_note(&mut self, edit: Format) {
        self.font_menu = None;
        if let Some(item) = self.current_mut().filter(|i| i.kind == "note") {
            let mut style = Style::parse(item.crop_json.as_deref());
            edit.apply(&mut style);
            item.crop_json = serde_json::to_string(&style).ok();
        }
    }
}
pub(super) fn toolbar(area: Div, i: &BoardItem, st: &CanvasState, cx: &Context<Studio>) -> Div {
    let style = Style::parse(i.crop_json.as_deref());
    let index = FONTS
        .iter()
        .position(|f| f.1 == style.font_family)
        .unwrap_or_default();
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
                    s.save_board();
                    cx.notify();
                }),
            )
    };
    let size = st.region.get().size;
    let width = f32::from(size.width).clamp(1., 720.);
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
    let id = i.id.clone();
    let trigger = hud::pill()
        .id("note-font")
        .h(px(30.))
        .px_2()
        .gap_2()
        .cursor_pointer()
        .hover(|b| b.bg(rgb(0x30313b)))
        .child(FONTS[index].0)
        .child(icon("down").size(px(13.)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, _, w, cx| {
                w.prevent_default();
                cx.stop_propagation();
                s.board.font_menu = Some(id.clone());
                cx.notify();
            }),
        );
    let stepper = hud::pill()
        .child(change(1, Format::Size(-1)).text_base().child("−"))
        .child(
            div()
                .font_family("Consolas")
                .text_center()
                .w(px(28.))
                .rounded_md()
                .bg(rgb(0x282933))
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
    let mut backgrounds = bar().gap_0p5().flex_shrink_0();
    for (n, c) in BACK.into_iter().enumerate() {
        backgrounds = backgrounds.child(hud::swatch(
            change(n + 10, Format::Background(c)),
            c,
            c == style.bg_color,
        ));
    }
    let mut text = bar().gap_0p5().flex_shrink_0();
    for (n, c) in TEXT.into_iter().enumerate() {
        text = text.child(hud::swatch(
            change(n + 20, Format::Text(c)),
            c << 8 | 255,
            c == style.text_color,
        ));
    }
    let tools = hud::toolbar("note-toolbar")
        .max_w(px(width))
        .child(trigger)
        .child(hud::divider())
        .child(stepper)
        .child(hud::divider())
        .child(hud::active(
            change(3, Format::Bold)
                .font_weight(FontWeight::BOLD)
                .child("B"),
            style.bold,
        ))
        .child(align)
        .child(hud::divider())
        .child(backgrounds)
        .child(hud::divider())
        .child(text);
    let area = area.child(
        stack()
            .absolute()
            .left(px(left))
            .top(px(top))
            .max_w(px(width))
            .child(ui::horizontal(
                stack().max_w(px(width)),
                &st.note_bar,
                tools,
            )),
    );
    if st.font_menu.as_ref() != Some(&i.id) {
        return area;
    }
    // A sibling of the scrolling toolbar so the list is never clipped by its viewport.
    let menu_top = if top + 188. <= height {
        top + 50.
    } else {
        (top - 142.).max(0.)
    };
    let mut menu = stack()
        .absolute()
        .occlude()
        .left(px(left + 6.))
        .top(px(menu_top))
        .w(px(148.))
        .p_1()
        .gap_0p5()
        .rounded_lg()
        .shadow_2xl()
        .bg(rgb(0x1e1f27))
        .border_1()
        .border_color(rgba(0xffffff1a))
        .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
        .on_mouse_down_out(cx.listener(|s, _, w, cx| {
            s.board.font_menu = None;
            w.prevent_default();
            cx.stop_propagation();
            cx.notify();
        }))
        .on_mouse_down(MouseButton::Left, |_, w, cx| {
            w.prevent_default();
            cx.stop_propagation()
        });
    for (n, (label, family)) in FONTS.into_iter().enumerate() {
        menu = menu.child(
            hud::active(change(30 + n, Format::Font(n)), index == n)
                .w_full()
                .h(px(30.))
                .px_2()
                .justify_between()
                .child(div().font_family(family).child(label))
                .when(index == n, |d| {
                    d.child(div().text_color(rgb(0x7dd3fc)).child("✓"))
                }),
        );
    }
    area.child(menu)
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
        (2, 0, TEXT[1])
    );
    let mut st = CanvasState {
        font_menu: Some("id".into()),
        editing: Some("id".into()),
        ..Default::default()
    };
    st.active = Some(Board {
        nodes: vec![],
        edges: vec![],
        groups: vec![],
        recipes: vec![],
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
    st.format_note(Format::Font(2));
    let note = st.current().unwrap();
    assert_eq!(
        Style::parse(note.crop_json.as_deref()).font_family,
        "Consolas"
    );
    assert_eq!(note.note_text, "first\nsecond");
    assert!(st.font_menu.is_none());
    assert_eq!(st.editing.as_deref(), Some("id"));
}
#[core::prelude::v1::test]
fn note_styles() {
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
        if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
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
    let mut buf = Buffer::new(fonts, Metrics::new(size, size * 1.35));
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
