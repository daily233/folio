use super::*;
use std::{
    cell::RefCell,
    ops::Range,
    rc::{Rc, Weak},
};

/// All fragments of a document (including table cells) share one byte space.
#[derive(Default)]
struct Document {
    text: String,
    parts: Vec<(usize, TextLayout)>,
}
#[derive(Clone)]
pub(crate) struct Book(String, Rc<RefCell<Document>>);

pub(crate) struct Selection {
    id: String,
    text: String,
    live: RefCell<Weak<RefCell<Document>>>,
    anchor: usize,
    head: usize,
    dragging: bool,
}

struct Row {
    bytes: Range<usize>,
    top: Pixels,
    height: Pixels,
    left: Pixels,
    // Positions in the unwrapped line, including the terminal caret.
    stops: Vec<(usize, Pixels)>,
}
impl Row {
    fn x(&self, i: usize) -> Pixels {
        let n = self.stops.partition_point(|&(j, _)| j < i);
        self.left + self.stops[n.min(self.stops.len() - 1)].1 - self.stops[0].1
    }
    fn hit(&self, x: Pixels, character: bool) -> usize {
        let local = x - self.left + self.stops[0].1;
        if x <= self.left {
            return self.bytes.start;
        }
        for pair in self.stops.windows(2) {
            // Double-click the glyph under the pointer, including its right half.
            if (character && local < pair[1].1)
                || (!character && local <= (pair[0].1 + pair[1].1) / 2.)
            {
                return pair[0].0;
            }
        }
        self.bytes.end
    }
}

// Keep both carets at a soft wrap. TextLayout::position_for_index only
// exposes the trailing one, even when the pointer is on the next row.
fn rows(base: usize, layout: &TextLayout) -> Vec<Row> {
    let origin = layout.bounds().origin;
    let height = layout.line_height();
    let mut rows = Vec::new();
    let mut offset = 0;
    while let Some(line) = layout.line_layout_for_index(offset) {
        let start = base + offset;
        let mut wraps = line.wrap_boundaries().iter().peekable();
        let glyphs = line
            .runs()
            .iter()
            .enumerate()
            .flat_map(|(r, run)| {
                run.glyphs
                    .iter()
                    .enumerate()
                    .map(move |(g, glyph)| (r, g, glyph))
            })
            .map(|(r, g, glyph)| {
                let wrap = wraps
                    .next_if(|b| b.run_ix == r && b.glyph_ix == g)
                    .is_some();
                (start + glyph.index, glyph.position.x, wrap)
            });
        append_line(
            &mut rows,
            origin,
            height,
            start..start + line.len(),
            line.unwrapped_layout.width,
            glyphs,
        );
        offset += line.len() + 1;
        if offset > layout.len() {
            break;
        }
    }
    rows
}

fn append_line(
    rows: &mut Vec<Row>,
    origin: Point<Pixels>,
    height: Pixels,
    bytes: Range<usize>,
    width: Pixels,
    glyphs: impl Iterator<Item = (usize, Pixels, bool)>,
) {
    let mut stops = vec![(bytes.start, px(0.))];
    for (index, x, wrap) in glyphs.chain([(bytes.end, width, true)]) {
        if wrap {
            let start = stops[0].0;
            stops.push((index, x));
            rows.push(Row {
                bytes: start..index,
                top: origin.y + height * rows.len() as f32,
                height,
                left: origin.x,
                stops,
            });
            stops = vec![(index, x)];
        } else if index > stops.last().unwrap().0 {
            stops.push((index, x));
        }
    }
}

fn hit(lines: &[Row], p: Point<Pixels>, character: bool) -> (usize, Range<usize>) {
    let Some(first) = lines.first() else {
        return (0, 0..0);
    };
    if p.y < first.top {
        return (first.bytes.start, first.bytes.clone());
    }
    let i = lines.partition_point(|r| r.top <= p.y) - 1;
    let r = &lines[i];
    let index = if i + 1 == lines.len() && p.y > r.top + r.height {
        r.bytes.end
    } else {
        r.hit(p.x, character)
    };
    (index, r.bytes.clone())
}

// Paragraph spacing belongs to the preceding row up to the next top.
// Horizontal distance only breaks ties between cells in the same band.
fn fragment(
    bounds: impl Iterator<Item = Bounds<Pixels>>,
    mut p: Point<Pixels>,
) -> Option<(usize, Point<Pixels>)> {
    let mut bottom = -Pixels::MAX;
    let (i, b) = bounds
        .inspect(|b| bottom = bottom.max(b.bottom()))
        .enumerate()
        .min_by_key(|(_, b)| {
            (
                b.top() > p.y,
                (p.y - b.top()).abs(),
                (p.x - p.x.clamp(b.left(), b.right())).abs(),
            )
        })?;
    if p.y <= bottom {
        p.y = p.y.min(b.bottom())
    }
    Some((i, p))
}

impl Document {
    fn locate(&self, p: Point<Pixels>, character: bool) -> (usize, Range<usize>) {
        let Some((part, p)) = fragment(self.parts.iter().map(|(_, layout)| layout.bounds()), p)
        else {
            return (0, 0..0);
        };
        let (base, layout) = &self.parts[part];
        let (i, line) = hit(&rows(*base, layout), p, character);
        (self.text.floor_char_boundary(i), line)
    }
}

fn word(text: &str, index: usize, line: Range<usize>) -> Range<usize> {
    if line.is_empty() {
        return line;
    }
    let at = if index == line.end {
        text[..index].char_indices().next_back().unwrap().0
    } else {
        index
    };
    let class = |c: char| match c {
        '\u{3400}'..='\u{9fff}' | '\u{20000}'..='\u{323af}' => 1,
        '_' => 2,
        c if c.is_alphanumeric() => 2,
        c if c.is_whitespace() && c != '\n' => 3,
        _ => 0,
    };
    let c = text[at..].chars().next().unwrap();
    let kind = class(c);
    let mut range = at..at + c.len_utf8();
    if kind != 0 {
        for (i, c) in text[..at].char_indices().rev() {
            if class(c) != kind {
                break;
            }
            range.start = i;
        }
        for c in text[range.end..].chars() {
            if class(c) != kind {
                break;
            }
            range.end += c.len_utf8();
        }
    }
    range
}

impl Selection {
    fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }
    pub(super) fn expired(&self) -> bool {
        self.live.borrow().strong_count() == 0
    }
    pub(super) fn copy(&self) -> Option<String> {
        if self.expired() {
            return None;
        }
        self.text
            .get(self.range())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    }
    fn drag(&mut self, p: Point<Pixels>, down: bool) -> bool {
        if !self.dragging {
            return false;
        }
        self.dragging = down;
        let Some(doc) = self.live.borrow().upgrade() else {
            self.dragging = false;
            return false;
        };
        self.head = doc.borrow().locate(p, false).0;
        true
    }
}
impl Studio {
    pub(super) fn copy_selection(&self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.readonly_selection.as_ref().and_then(Selection::copy) else {
            return false;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.stop_propagation();
        w.prevent_default();
        true
    }
}

impl Book {
    pub fn new(id: String) -> Self {
        Self(id, Default::default())
    }
    fn press(&self, doc: &Document, at: usize, line: Range<usize>, clicks: usize) -> Selection {
        let range = match clicks {
            2 => word(&doc.text, at, line),
            3.. => line,
            _ => at..at,
        };
        Selection {
            id: self.0.clone(),
            text: doc.text.clone(),
            live: RefCell::new(Rc::downgrade(&self.1)),
            anchor: range.start,
            head: range.end,
            dragging: clicks == 1,
        }
    }
    pub fn part(&self, separator: &str, text: &str, cx: &mut Context<Studio>) -> Div {
        let mut doc = self.1.borrow_mut();
        if !doc.parts.is_empty() {
            doc.text.push_str(separator)
        }
        let base = doc.text.len();
        doc.text.push_str(text);
        let styled = StyledText::new(text.to_owned());
        let layout = styled.layout().clone();
        doc.parts.push((base, layout.clone()));
        let book = self.clone();
        let paint = self.clone();
        let studio = cx.entity().downgrade();
        div()
            .relative()
            .w_full()
            .min_w_0()
            .whitespace_normal()
            .text_left()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    let doc = book.1.borrow();
                    let (at, line) = doc.locate(e.position, e.click_count == 2);
                    s.readonly_selection = Some(book.press(&doc, at, line, e.click_count));
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, w, cx| {
                        let Some(studio) = studio.upgrade() else {
                            return;
                        };
                        let Some(sel) = studio.read(cx).readonly_selection.as_ref() else {
                            return;
                        };
                        if sel.id != paint.0 {
                            return;
                        }
                        if base == 0 && sel.text == paint.1.borrow().text {
                            sel.live.replace(Rc::downgrade(&paint.1));
                        }
                        if !sel.live.borrow().ptr_eq(&Rc::downgrade(&paint.1)) {
                            return;
                        }
                        let range = sel.range();
                        if range.is_empty()
                            || range.end <= base
                            || range.start > base + layout.len()
                        {
                            return;
                        }
                        for row in rows(base, &layout) {
                            let a = range.start.max(row.bytes.start);
                            let b = range.end.min(row.bytes.end);
                            let newline = b == row.bytes.end
                                && range.end > b
                                && sel.text.as_bytes().get(b) == Some(&b'\n');
                            if a < b || (a == b && newline) {
                                w.paint_quad(fill(
                                    Bounds::new(
                                        point(row.x(a), row.top),
                                        size(
                                            row.x(b) - row.x(a)
                                                + if newline { px(3.) } else { px(0.) },
                                            row.height,
                                        ),
                                    ),
                                    rgba(0x438ada99),
                                ));
                            }
                        }
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(styled)
    }
}

pub(super) fn selectable(id: String, text: &str, cx: &mut Context<Studio>) -> Div {
    Book::new(id).part("", text, cx)
}

pub(super) fn capture(cx: &mut Context<Studio>) -> impl IntoElement + use<> {
    let clear = cx.listener(|s, _: &MouseDownEvent, _, cx| {
        if s.readonly_selection.take().is_some() {
            cx.notify()
        }
    });
    let motion = cx.listener(|s, e: &MouseMoveEvent, _, cx| {
        if s.readonly_selection
            .as_mut()
            .is_some_and(|sel| sel.drag(e.position, e.pressed_button == Some(MouseButton::Left)))
        {
            cx.stop_propagation();
            cx.notify()
        }
    });
    let release = cx.listener(|s, e: &MouseUpEvent, _, cx| {
        if e.button == MouseButton::Left
            && s.readonly_selection
                .as_mut()
                .is_some_and(|sel| sel.drag(e.position, false))
        {
            cx.stop_propagation();
            cx.notify()
        }
    });
    canvas(
        |_, _, _| (),
        move |_, _, w, _| {
            w.on_mouse_event(move |e: &MouseDownEvent, phase, w, cx| {
                if phase.capture() {
                    clear(e, w, cx)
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
    .size_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    const TEXT: &str = "上行\n中文回退🙂！\nA尾";
    fn sample(y: f32) -> (Book, Vec<Row>) {
        let book = Book::new("user-1".into());
        book.1.borrow_mut().text = TEXT.into();
        let mut rows = vec![];
        let mut offset = 0;
        for text in TEXT.split('\n') {
            let mut width = px(0.);
            let glyphs = text
                .char_indices()
                .map(|(i, c)| {
                    let x = width;
                    width += px(match c {
                        '🙂' => 24.,
                        'A' => 8.,
                        _ => 16.,
                    });
                    (offset + i, x, c == '回')
                })
                .collect::<Vec<_>>();
            append_line(
                &mut rows,
                point(px(40.), px(y)),
                px(20.),
                offset..offset + text.len(),
                width,
                glyphs.into_iter(),
            );
            offset += text.len() + 1;
        }
        (book, rows)
    }
    fn pos(x: f32, y: f32) -> Point<Pixels> {
        point(px(x), px(y))
    }
    #[core::prelude::v1::test]
    fn retreat_stays_in_wrapped_row_at_seams_and_after_scroll() {
        for origin in [0., -117.5, 214.25] {
            let (_, rows) = sample(origin);
            let row = &rows[2];
            assert_eq!(&TEXT[row.bytes.clone()], "回退🙂！");
            assert_eq!(row.x(row.bytes.start), px(40.));
            assert_eq!(row.x(row.bytes.end), px(112.));
            for dy in [0., 0.001, 10., 19.999] {
                let y = origin + 40. + dy;
                let anchor = hit(&rows, pos(72., y), false).0;
                assert_eq!(anchor, row.bytes.start + 6);
                let mut previous = row.bytes.end;
                for x in (-30..=150).rev() {
                    let (head, line) = hit(&rows, pos(x as f32, y), false);
                    assert_eq!(line, row.bytes);
                    assert!(row.bytes.start <= head && head <= previous);
                    assert!(TEXT.is_char_boundary(head));
                    previous = head;
                }
                assert_eq!(previous, row.bytes.start);
            }
        }
    }
    #[core::prelude::v1::test]
    fn cross_anchor_and_return_preserves_exact_substrings() {
        let (book, rows) = sample(0.);
        let mut sel = book.press(&book.1.borrow(), 16, rows[2].bytes.clone(), 1);
        for (x, y, expected) in [
            (200., 45., "退🙂！"),
            (48., 65., "退🙂！\nA"),
            (96., 42., "退🙂"),
            (40., 40., "回"),
            (56., 25., "文回"),
            (56., 5., "行\n中文回"),
            (56., 48., ""),
        ] {
            sel.head = hit(&rows, pos(x, y), false).0;
            assert_eq!(sel.anchor, 16);
            assert_eq!(&TEXT[sel.range()], expected);
            assert_eq!(sel.copy().as_deref().unwrap_or(""), expected);
        }
        assert!(sel.copy().is_none());
    }
    #[core::prelude::v1::test]
    fn clamps_in_both_axes_and_respects_emoji_midpoint() {
        let (_, rows) = sample(0.);
        for (x, y, index) in [
            (999., -0.1, 0),
            (-99., 81., TEXT.len()),
            (-99., 59., 13),
            (999., 40., 26),
            (84., 50., 19),
            (84.1, 50., 23),
            (40., 60., 27),
            (999., 39.99, 13),
        ] {
            assert_eq!(hit(&rows, pos(x, y), false).0, index);
        }
        let mut blank = vec![];
        append_line(
            &mut blank,
            pos(0., 0.),
            px(20.),
            4..4,
            px(0.),
            std::iter::empty(),
        );
        assert_eq!(hit(&blank, pos(120., 10.), false), (4, 4..4));
    }
    #[core::prelude::v1::test]
    fn word_and_visual_line_selection() {
        let (book, rows) = sample(0.);
        let doc = book.1.borrow();
        for (x, count, expected) in [
            (71., 2, "中文回退"),
            (92., 2, "🙂"),
            (110., 2, "！"),
            (85., 3, "回退🙂！"),
        ] {
            let (at, line) = hit(&rows, pos(x, 45.), count == 2);
            let sel = book.press(&doc, at, line, count);
            assert_eq!(sel.copy().as_deref(), Some(expected));
            assert!(!sel.dragging);
        }
        let text = "test_2中文";
        assert_eq!(&text[word(text, 3, 0..text.len())], "test_2");
    }
    #[core::prelude::v1::test]
    fn paragraph_gap_and_cell_edges_follow_vertical_bands() {
        let cells = [
            Bounds::new(pos(0., 0.), size(px(50.), px(20.))),
            Bounds::new(pos(60., 0.), size(px(50.), px(20.))),
            Bounds::new(pos(0., 28.), size(px(120.), px(20.))),
        ];
        assert_eq!(
            fragment(cells.into_iter(), pos(85., 27.99)),
            Some((1, pos(85., 20.)))
        );
        assert_eq!(
            fragment(cells.into_iter(), pos(-10., 28.)),
            Some((2, pos(-10., 28.)))
        );
        assert_eq!(
            fragment(cells.into_iter(), pos(20., 50.)),
            Some((2, pos(20., 50.)))
        );
    }
    #[core::prelude::v1::test]
    fn switching_bubbles_replaces_selection_and_detached_views_cannot_copy() {
        let (a, rows) = sample(0.);
        let mut current = a.press(&a.1.borrow(), 0, rows[0].bytes.clone(), 3);
        assert_eq!(current.copy().as_deref(), Some("上行"));
        let b = Book::new("answer-1".into());
        b.1.borrow_mut().text = "<br>\n🙂".into();
        current = b.press(&b.1.borrow(), 4, 0..4, 1);
        assert_ne!(current.id, a.0);
        assert!(current.copy().is_none());
        current.head = 0;
        assert_eq!(current.copy().as_deref(), Some("<br>"));
        drop(b);
        assert!(current.copy().is_none());
    }
}
