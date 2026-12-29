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
pub(super) fn toolbar(i: &BoardItem, st: &CanvasState, cx: &Context<Studio>) -> impl IntoElement {
    let style = Style::parse(i.crop_json.as_deref());
    let index = FONTS
        .iter()
        .position(|f| f.1 == style.font_family)
        .unwrap_or_default();
    let change = |id: usize, label: String, op: Box<dyn Fn(&mut Style)>| {
        bar()
            .id(("note-fmt", id))
            .flex_shrink_0()
            .rounded_md()
            .h(px(25.))
            .px_1()
            .cursor_pointer()
            .hover(|v| v.bg(rgb(0x414153)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, _, w, cx| {
                    cx.stop_propagation();
                    w.prevent_default();
                    if let Some(item) = s.board.current_mut().filter(|i| i.kind == "note") {
                        let mut style = Style::parse(item.crop_json.as_deref());
                        op(&mut style);
                        item.crop_json = serde_json::to_string(&style).ok();
                        s.save_board();
                        cx.notify();
                    }
                }),
            )
            .child(label)
    };
    let size = st.region.get().size;
    let width = f32::from(size.width).clamp(180., 510.);
    let x = (i.x * st.view.k + st.view.x) as f32;
    let y = (i.y * st.view.k + st.view.y) as f32;
    let top = if y >= 42. {
        y - 40.
    } else {
        y + (i.height * st.view.k) as f32 + 4.
    };
    let mut tools = bar()
        .id("note-toolbar")
        .absolute()
        .occlude()
        .left(px(x.clamp(0., (f32::from(size.width) - width).max(0.))))
        .top(px(top.clamp(0., (f32::from(size.height) - 38.).max(0.))))
        .max_w(px(width))
        .overflow_x_scroll()
        .p_1()
        .rounded_lg()
        .shadow_lg()
        .bg(rgb(0x262630))
        .text_xs()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(change(
            0,
            FONTS[index].0.into(),
            Box::new(move |s| s.font_family = FONTS[(index + 1) % 4].1.into()),
        ))
        .child(change(
            1,
            "A−".into(),
            Box::new(|s| s.font_size = (s.font_size - 1).max(11)),
        ))
        .child(style.font_size.to_string())
        .child(change(
            2,
            "A+".into(),
            Box::new(|s| s.font_size = (s.font_size + 1).min(48)),
        ))
        .child(
            change(3, "B".into(), Box::new(|s| s.bold = !s.bold))
                .font_weight(FontWeight::BOLD)
                .when(style.bold, |b| b.text_color(rgb(0x7dd3fc))),
        )
        .child(change(
            4,
            ["左", "中", "右"][style.align as usize].into(),
            Box::new(|s| s.align = (s.align + 1) % 3),
        ));
    for (n, c) in BACK.into_iter().enumerate() {
        tools = tools.child(
            change(
                n + 5,
                if c == 0 { "∅".into() } else { String::new() },
                Box::new(move |s| {
                    if s.text_color == TEXT[0] && c != BACK[0] {
                        s.text_color = TEXT[1]
                    } else if s.text_color == TEXT[1] && c == BACK[0] {
                        s.text_color = TEXT[0]
                    }
                    s.bg_color = c;
                }),
            )
            .size(px(17.))
            .px_0()
            .justify_center()
            .bg(rgba(c))
            .border_1()
            .border_color(if c == style.bg_color {
                rgb(0x38bdf8)
            } else {
                rgb(0x555562)
            }),
        )
    }
    tools = tools.child("字");
    for (n, c) in TEXT.into_iter().enumerate() {
        tools = tools.child(
            change(n + 20, String::new(), Box::new(move |s| s.text_color = c))
                .size(px(16.))
                .rounded_full()
                .bg(rgb(c))
                .border_1()
                .border_color(if c == style.text_color {
                    rgb(0x38bdf8)
                } else {
                    rgb(0x555562)
                }),
        )
    }
    tools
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
