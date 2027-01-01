#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Font,
    Size,
    TextColor,
    BgColor,
}

pub struct Popup {
    owner: String,
    pub kind: Menu,
    pub hover: Option<u32>,
}
#[derive(Default)]
pub struct Hud(Option<Popup>);
impl Hud {
    pub fn escape(&mut self, key: &str) -> bool {
        key == "escape" && self.dismiss()
    }
    pub fn dismiss(&mut self) -> bool {
        self.0.take().is_some()
    }
    pub fn popup(&self, id: &str) -> Option<&Popup> {
        self.0.as_ref().filter(|p| p.owner == id)
    }
    pub fn sync(&mut self, visible: Option<&str>) {
        if self
            .0
            .as_ref()
            .is_some_and(|p| Some(p.owner.as_str()) != visible)
        {
            self.dismiss();
        }
    }
    pub fn toggle(&mut self, id: &str, kind: Menu) {
        let close = self.popup(id).is_some_and(|p| p.kind == kind);
        self.0 = (!close).then(|| Popup {
            owner: id.into(),
            kind,
            hover: None,
        });
    }
    pub fn hover(&mut self, id: &str, kind: Menu, color: u32, over: bool) {
        if let Some(p) = self.0.as_mut().filter(|p| p.owner == id && p.kind == kind)
            && (over || p.hover == Some(color))
        {
            p.hover = over.then_some(color);
        }
    }
    pub fn preview(&self, id: &str, text: u32, bg: u32) -> (u32, u32) {
        match self.popup(id).and_then(|p| Some((p.kind, p.hover?))) {
            Some((Menu::TextColor, c)) => (c, bg),
            Some((Menu::BgColor, c)) => (adapt_text(text, c), c),
            _ => (text, bg),
        }
    }
}

pub fn is_light_background(rgba: u32) -> bool {
    if rgba & 255 == 0 {
        return false;
    }
    let linear = |shift: u32| {
        let x = ((rgba >> shift) & 255) as f64 / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(24) + 0.7152 * linear(16) + 0.0722 * linear(8) > 0.5
}
pub fn adapt_text(text: u32, bg: u32) -> u32 {
    match (text, is_light_background(bg)) {
        (0xffffff, true) => 0x1e1e24,
        (0x1e1e24 | 0x302821, false) => 0xffffff,
        _ => text,
    }
}
// Reserve the toolbar and its horizontal scrollbar even in short viewports.
pub fn menu_position(top: f32, height: f32, desired: f32) -> (f32, f32) {
    let below = (height - top - 54.).max(0.);
    let above = (top - 4.).max(0.);
    if below >= desired || below >= above {
        ((top + 54.).min(height), desired.min(below))
    } else {
        let h = desired.min(above);
        (above - h, h)
    }
}
#[cfg(test)]
mod tests {
    use super::{Hud, Menu::*, adapt_text, is_light_background};
    #[test]
    fn placement() {
        assert_eq!(super::menu_position(350., 500., 148.), (198., 148.));
        assert_eq!(super::menu_position(40., 500., 148.), (94., 148.));
        assert_eq!(super::menu_position(60., 180., 206.), (114., 66.));
    }
    #[test]
    fn contrast() {
        for bg in [
            0xf5f3eeff, 0xffdf91ff, 0xffd0b5ff, 0xfbcfe8ff, 0xddd6feff, 0xbae6fdff, 0xbbf7d0ff,
        ] {
            assert!(is_light_background(bg));
            assert_eq!(adapt_text(0xffffff, bg), 0x1e1e24);
            assert_eq!(adapt_text(0xffca54, bg), 0xffca54);
        }
        for bg in [
            0, 0xffffff00, 0x2a2b36ff, 0x253759ff, 0x353876ff, 0x145349ff, 0x7c2d46ff, 0x5b3385ff,
            0x808080ff,
        ] {
            assert!(!is_light_background(bg));
            for text in [0x302821, 0x1e1e24] {
                assert_eq!(adapt_text(text, bg), 0xffffff);
            }
            assert_eq!(adapt_text(0x74d5ff, bg), 0x74d5ff);
        }
    }
    #[test]
    fn exclusive_and_dismiss() {
        let mut h = Hud::default();
        for kind in [Font, Size, TextColor, BgColor] {
            h.toggle("a", kind);
            assert_eq!(h.popup("a").unwrap().kind, kind);
        }
        h.toggle("a", BgColor);
        assert!(!h.dismiss());
        for visible in [None, Some("b"), Some("a")] {
            h.toggle("a", TextColor);
            h.hover("a", TextColor, 42, true);
            h.sync(visible);
            assert!(!h.escape("enter"));
            assert_eq!(h.escape("escape"), visible == Some("a"));
            assert_eq!(h.preview("a", 1, 2), (1, 2));
        }
    }
    #[test]
    fn transient_preview() {
        let mut h = Hud::default();
        h.toggle("a", BgColor);
        h.hover("a", BgColor, 0xffdf91ff, true);
        assert_eq!(h.preview("a", 0xffffff, 0), (0x1e1e24, 0xffdf91ff));
        assert_eq!(h.preview("b", 0xffffff, 0), (0xffffff, 0));
        h.toggle("a", TextColor);
        assert_eq!(h.preview("a", 1, 2), (1, 2));
        h.hover("a", TextColor, 3, true);
        h.hover("a", TextColor, 4, true);
        h.hover("a", TextColor, 3, false);
        assert_eq!(h.preview("a", 1, 2), (4, 2));
        h.hover("a", TextColor, 4, false);
        assert_eq!(h.preview("a", 1, 2), (1, 2));
    }
}
