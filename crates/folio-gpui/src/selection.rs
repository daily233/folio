use std::ops::Range;

#[derive(Default)]
pub struct Selection {
    pub id: String,
    pub text: String,
    pub anchor: usize,
    pub head: usize,
}
impl Selection {
    pub fn range(&self, id: &str, text: &str) -> Option<Range<usize>> {
        (self.id == id && self.text == text && self.anchor != self.head)
            .then_some(self.anchor.min(self.head)..self.anchor.max(self.head))
    }
    pub fn copy(&self) -> Option<String> {
        self.text
            .get(self.range(&self.id, &self.text)?)
            .map(str::to_owned)
    }
}

// GPUI's line height already includes the leading on both sides of each row.
pub enum Row {
    Above,
    Centre(f32),
    Below,
}
pub fn row(y: f32, height: f32, bottom: f32) -> Row {
    if y < 0. {
        return Row::Above;
    }
    if height <= 0. || y >= bottom {
        return Row::Below;
    }
    Row::Centre(((y / height).floor() + 0.5) * height)
}
pub fn hit(text: &str, line: Range<usize>, index: usize, clicks: usize) -> Range<usize> {
    let start = text.ceil_char_boundary(line.start.min(text.len()));
    let end = text
        .floor_char_boundary(line.end.min(text.len()))
        .max(start);
    let at = text.floor_char_boundary(index.clamp(start, end));
    if clicks >= 3 {
        return start..end;
    }
    if clicks != 2 || start == end {
        return at..at;
    }
    let class = |c: char| {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() || c == '_' {
            1
        } else {
            2
        }
    };
    let mut a = if at == end {
        text.floor_char_boundary(end - 1)
    } else {
        at
    };
    let c = text[a..end].chars().next().unwrap();
    let mut b = a + c.len_utf8();
    if class(c) != 2 {
        for v in text[start..a]
            .chars()
            .rev()
            .take_while(|v| class(*v) == class(c))
        {
            a -= v.len_utf8()
        }
        for v in text[b..end].chars().take_while(|v| class(*v) == class(c)) {
            b += v.len_utf8()
        }
    }
    a..b
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leading_and_reverse() {
        assert!(matches!(row(-0.1, 20., 60.), Row::Above));
        assert!(matches!(row(19.99, 20., 60.), Row::Centre(10.)));
        assert!(matches!(row(20., 20., 60.), Row::Centre(30.)));
        assert!(matches!(row(59.99, 20., 60.), Row::Centre(50.)));
        assert!(matches!(row(61., 20., 60.), Row::Below));
        let text = "abc\n中🙂，文";
        let mut s = Selection {
            id: "a".into(),
            text: text.into(),
            anchor: 7,
            head: text.len(),
        };
        assert_eq!(s.copy().unwrap(), "🙂，文");
        s.head = hit(text, 4..text.len(), 12, 1).end;
        assert_eq!(s.copy().unwrap(), "🙂");
        s.head = hit(text, 4..text.len(), 0, 1).end;
        assert_eq!(s.head, 4);
        assert_eq!(s.copy().unwrap(), "中");
        s.head = 1;
        assert_eq!(s.copy().unwrap(), "bc\n中");
    }
    #[test]
    fn wrapped_line_edges() {
        let t = "previous中文🙂next";
        let visual = 8..18;
        for x in 0..=t.len() {
            let caret = hit(t, visual.clone(), x, 1);
            assert!(caret.start >= 8 && caret.end <= 18 && t.is_char_boundary(caret.end));
        }
        assert_eq!(&t[hit(t, visual, 0, 3)], "中文🙂");
    }
    #[test]
    fn owner_and_copy_priority() {
        let mut s = Selection {
            id: "a".into(),
            text: "hi".into(),
            anchor: 0,
            head: 2,
        };
        assert_eq!(s.range("b", "hi"), None);
        assert_eq!(s.range("a", "changed"), None);
        assert_eq!(s.copy().as_deref().unwrap_or("input"), "hi");
        s.head = 0;
        assert_eq!(s.copy().as_deref().unwrap_or("input"), "input");
    }
    #[test]
    fn utf8_and_clicks() {
        let t = "中🙂 hello";
        for i in 0..=t.len() + 1 {
            for n in 1..=3 {
                assert!(t.get(hit(t, 0..t.len(), i, n)).is_some())
            }
        }
        assert_eq!(&t[hit(t, 0..t.len(), 4, 2)], "🙂");
        assert_eq!(&t[hit(t, 0..t.len(), 9, 2)], "hello");
        assert_eq!(&t[hit(t, 3..7, 5, 3)], "🙂");
    }
}
