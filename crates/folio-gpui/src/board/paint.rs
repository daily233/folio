use super::*;
use serde::{Deserialize, Serialize};
type P = (f64, f64);
#[derive(Default, Copy, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum Tool {
    #[default]
    Off,
    Pen,
    Arrow,
    Rect,
    Erase,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Stroke {
    tool: Tool,
    pub(super) color: u32,
    pub(super) width: f64,
    points: Vec<P>,
}
#[derive(Default)]
pub(super) struct Ink {
    pub tool: Tool,
    color: usize,
    width: usize,
    draft: Stroke,
}
const COLORS: [u32; 6] = [0xff5151, 0xffcc36, 0x429bff, 0x44db92, 0xffffff, 0x030306];
const WIDTH: [f64; 4] = [2., 4., 8., 16.];
fn sub(a: P, b: P) -> P {
    (a.0 - b.0, a.1 - b.1)
}
fn distance(p: P, a: P, b: P) -> f64 {
    let (x, y) = sub(p, a);
    let (u, v) = sub(b, a);
    let t = ((x * u + y * v) / (u * u + v * v).max(1e-15)).clamp(0., 1.);
    (x - t * u).hypot(y - t * v)
}
fn intersects(a: P, b: P, c: P, d: P, r: f64) -> bool {
    let side = |a: P, b: P, c: P| {
        let (x, y) = sub(b, a);
        let (u, v) = sub(c, a);
        x * v - y * u
    };
    (side(a, b, c) * side(a, b, d) < 0. && side(c, d, a) * side(c, d, b) < 0.)
        || [
            distance(a, c, d),
            distance(b, c, d),
            distance(c, a, b),
            distance(d, a, b),
        ]
        .into_iter()
        .any(|n| n <= r)
}
impl Stroke {
    pub(super) fn path(&self) -> Vec<P> {
        let (Some(&a), Some(&b)) = (self.points.first(), self.points.last()) else {
            return vec![];
        };
        if a == b && self.points.len() <= 2 {
            return vec![a, a];
        }
        match self.tool {
            Tool::Rect => vec![a, (b.0, a.1), b, (a.0, b.1), a],
            Tool::Arrow => {
                let (x, y) = sub(a, b);
                let len = x.hypot(y);
                let k = ((12. + self.width * 3.) / len).min(0.6);
                let wing = |s: f64| (b.0 + k * (x - s * y), b.1 + k * (y + s * x));
                vec![a, b, wing(0.45), b, wing(-0.45)]
            }
            Tool::Pen if self.points.len() > 2 => {
                // Two Chaikin passes, keeping both ends fixed.
                let mut points = self.points.clone();
                for _ in 0..2 {
                    let mut out = Vec::with_capacity(points.len() * 2);
                    out.push(a);
                    for pair in points.windows(2) {
                        let [u, v] = [pair[0], pair[1]];
                        for t in [0.25, 0.75] {
                            out.push((u.0 + (v.0 - u.0) * t, u.1 + (v.1 - u.1) * t));
                        }
                    }
                    out.push(b);
                    points = out;
                }
                points
            }
            _ => self.points.clone(),
        }
    }
    fn hit(&self, a: P, b: P, r: f64) -> bool {
        self.path()
            .windows(2)
            .any(|p| intersects(a, b, p[0], p[1], r + self.width / 2.))
    }
    pub(super) fn raster(&self, v: View, width: u32, height: u32, scale: f64) -> Option<Raster> {
        let radius = (self.width * v.k).max(0.65) * scale * 0.5;
        let pad = radius + 0.75;
        let points: Vec<_> = self
            .path()
            .into_iter()
            .map(|(x, y)| ((x * v.k + v.x) * scale, (y * v.k + v.y) * scale))
            .collect();
        let (mut left, mut top, mut right, mut bottom) = (width, height, 0, 0);
        for &(x, y) in &points {
            left = left.min((x - pad).floor() as u32);
            top = top.min((y - pad).floor() as u32);
            right = right.max((x + pad).ceil() as u32).min(width);
            bottom = bottom.max((y + pad).ceil() as u32).min(height);
        }
        if left >= right || top >= bottom {
            return None;
        }
        let [_, r, g, b] = self.color.to_be_bytes();
        let mut pixels =
            image::RgbaImage::from_pixel(right - left, bottom - top, image::Rgba([r, g, b, 0]));
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let (dx, dy) = sub(b, a);
            let len2 = (dx * dx + dy * dy).max(1e-15);
            let y0 = top.max((a.1.min(b.1) - pad).floor() as u32);
            let y1 = bottom.min((a.1.max(b.1) + pad).ceil() as u32);
            for y in y0..y1 {
                // Restrict each scanline to the part of the segment within one padded radius.
                let py = y as f64 + 0.5 - a.1;
                let at = |offset: f64| a.0 + dx * ((py + offset) / dy).clamp(0., 1.);
                let (u, v) = if dy == 0. {
                    (a.0, b.0)
                } else {
                    (at(-pad), at(pad))
                };
                let x0 = left.max((u.min(v) - pad).floor() as u32);
                let x1 = right.min((u.max(v) + pad).ceil() as u32);
                for x in x0..x1 {
                    let px = x as f64 + 0.5 - a.0;
                    let t = ((px * dx + py * dy) / len2).clamp(0., 1.);
                    let d = ((px - t * dx).powi(2) + (py - t * dy).powi(2)).sqrt();
                    let f = ((pad - d) / 1.5).clamp(0., 1.);
                    let alpha = (255. * f * f * (3. - 2. * f)).round() as u8;
                    let dst = &mut pixels.get_pixel_mut(x - left, y - top)[3];
                    *dst = (*dst).max(alpha);
                }
            }
        }
        Some(Raster { left, top, pixels })
    }
    fn render(self, id: String, v: View, cache: &Cache) -> impl IntoElement + use<> {
        let cache = cache.clone();
        if let Some(old) = cache.borrow_mut().get_mut(&id) {
            old.visible = true;
        }
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                use std::hash::{DefaultHasher, Hash, Hasher};
                let scale = w.scale_factor() as f64;
                let width = (f32::from(bounds.size.width) as f64 * scale).ceil() as u32;
                let height = (f32::from(bounds.size.height) as f64 * scale).ceil() as u32;
                let mut hash = DefaultHasher::new();
                (self.tool as u8, self.color, width, height).hash(&mut hash);
                for n in [self.width, v.x, v.y, v.k, scale] {
                    n.to_bits().hash(&mut hash);
                }
                for (x, y) in &self.points {
                    (x.to_bits(), y.to_bits()).hash(&mut hash);
                }
                let key = hash.finish();
                let mut cache = cache.borrow_mut();
                if cache.get(&id).is_none_or(|old| old.key != key) {
                    if let Some(old) = cache.remove(&id) {
                        let _ = w.drop_image(old.image);
                    }
                    let Some(Raster {
                        left,
                        top,
                        mut pixels,
                    }) = self.raster(v, width, height, scale)
                    else {
                        return;
                    };
                    let offset = point(coord(left as f64 / scale), coord(top as f64 / scale));
                    let size = size(
                        coord(pixels.width() as f64 / scale),
                        coord(pixels.height() as f64 / scale),
                    );
                    for p in pixels.pixels_mut() {
                        p.0.swap(0, 2);
                    }
                    let image = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]));
                    cache.insert(
                        id.clone(),
                        Cached {
                            key,
                            image,
                            offset,
                            size,
                            visible: false,
                        },
                    );
                }
                let entry = &cache[&id];
                let rect = Bounds::new(bounds.origin + entry.offset, entry.size);
                let _ = w.paint_image(rect, Default::default(), entry.image.clone(), 0, false);
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}
pub(super) struct Raster {
    pub left: u32,
    pub top: u32,
    pub pixels: image::RgbaImage,
}
pub(super) type Cache = Rc<std::cell::RefCell<HashMap<String, Cached>>>;
pub(super) struct Cached {
    key: u64,
    pub image: Arc<RenderImage>,
    offset: Point<Pixels>,
    size: Size<Pixels>,
    pub visible: bool,
}
pub(super) fn render(i: &BoardItem, v: View, cache: &Cache) -> impl IntoElement + use<> {
    serde_json::from_str::<Stroke>(&i.note_text)
        .unwrap_or_default()
        .render(i.id.clone(), v, cache)
}
impl CanvasState {
    pub(super) fn draw(&mut self, start: bool) {
        let p = self.view.world(self.point);
        let ink = &mut self.ink;
        if start {
            ink.draft = Stroke {
                tool: ink.tool,
                width: WIDTH[ink.width],
                color: COLORS[ink.color],
                points: vec![p],
            }
        }
        let pts = &mut ink.draft.points;
        let Some(&last) = pts.last() else { return };
        match ink.tool {
            Tool::Erase => {
                let r = 7. / self.view.k;
                if let Some(board) = &mut self.active {
                    board.items.retain(|i| {
                        i.kind != "stroke"
                            || i.x > last.0.max(p.0) + r
                            || i.y > last.1.max(p.1) + r
                            || i.x + i.width < last.0.min(p.0) - r
                            || i.y + i.height < last.1.min(p.1) - r
                            || !serde_json::from_str::<Stroke>(&i.note_text)
                                .is_ok_and(|s| s.hit(last, p, r))
                    })
                }
                pts[0] = p
            }
            Tool::Pen => {
                if distance(last, p, p) * self.view.k >= 1.25 {
                    pts.push(p)
                }
            }
            _ => {
                pts.truncate(1);
                pts.push(p)
            }
        }
    }
    pub(super) fn commit_ink(&mut self) {
        let s = std::mem::take(&mut self.ink.draft);
        if matches!(s.tool, Tool::Off | Tool::Erase) {
            return;
        }
        let Some(b) = &mut self.active else { return };
        let (mut x, mut y, mut r, mut d) = (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        );
        for (u, v) in s.path() {
            x = x.min(u - s.width);
            y = y.min(v - s.width);
            r = r.max(u + s.width);
            d = d.max(v + s.width)
        }
        b.items.push(BoardItem {
            id: uuid::Uuid::new_v4().to_string(),
            asset_id: None,
            kind: "stroke".into(),
            x,
            y,
            width: r - x,
            height: d - y,
            z_index: b.items.last().map_or(0, |i| i.z_index + 1),
            note_text: serde_json::to_string(&s).unwrap(),
            crop_json: None,
            depth_json: None,
            grade_json: None,
            flip_x: false,
            flip_y: false,
            grayscale: false,
        })
    }
}
impl Studio {
    pub(crate) fn drawing(&mut self, tool: Tool) {
        self.finish_note();
        self.end_drag();
        let st = &mut self.board;
        st.grading = None;
        st.graph.dismiss();
        st.selected = Default::default();
        st.panel = "";
        st.draft = None;
        st.ink.tool = if st.ink.tool == tool { Tool::Off } else { tool }
    }
}
pub(super) fn overlay(mut area: Div, st: &CanvasState, cx: &Context<Studio>) -> Div {
    let ink = &st.ink;
    if ink.tool == Tool::Off {
        return area;
    }
    if ink.tool != Tool::Erase && !ink.draft.points.is_empty() {
        area = area.child(
            ink.draft
                .clone()
                .render(String::new(), st.view, &st.strokes),
        )
    }
    let mut tools = hud::pill();
    for (t, name, key) in [
        (Tool::Pen, "画笔", "brush"),
        (Tool::Arrow, "箭头", "arrow"),
        (Tool::Rect, "矩形", "rect"),
        (Tool::Erase, "橡皮擦", "eraser"),
    ] {
        tools = tools.child(hud::active(
            button(name, "", cx, move |s, _, _| s.board.ink.tool = t)
                .gap_1()
                .child(icon(key))
                .child(name),
            ink.tool == t,
        ));
    }
    let mut colors = bar().flex_shrink_0().gap_0p5();
    for (n, c) in COLORS.into_iter().enumerate() {
        colors = colors.child(hud::swatch(
            button(("pigment", n), "", cx, move |s, _, _| s.board.ink.color = n),
            c << 8 | 255,
            n == ink.color,
        ));
    }
    let mut widths = hud::pill();
    for (n, d) in [4., 6., 8., 11.].into_iter().enumerate() {
        widths = widths.child(hud::active(
            button(("thickness", n), "", cx, move |s, _, _| {
                s.board.ink.width = n
            })
            .w(px(26.))
            .px_0()
            .child(div().size(px(d)).rounded_full().bg(rgb(0xe0e5ef))),
            n == ink.width,
        ));
    }
    area.child(
        stack()
            .absolute()
            .left_2()
            .top_2()
            .max_w_full()
            .child(ui::horizontal(
                stack().max_w_full(),
                &st.ink_bar,
                hud::toolbar("ink")
                    .child(tools)
                    .child(hud::divider())
                    .child(colors)
                    .child(hud::divider())
                    .child(widths)
                    .child(hud::divider())
                    .child(
                        button("exit-ink", "", cx, |s, _, _| s.drawing(Tool::Off))
                            .size(px(26.))
                            .px_0()
                            .justify_center()
                            .child(icon("close")),
                    ),
            )),
    )
}
#[core::prelude::v1::test]
fn stroke_hits() {
    let mut s = Stroke {
        tool: Tool::Rect,
        width: 2.,
        color: COLORS[1],
        points: vec![(-10., 0.), (30., 40.)],
    };
    let raw = serde_json::to_string(&s).unwrap();
    s = serde_json::from_str(&raw).unwrap();
    assert!(s.hit((5., -15.), (5., 55.), 1.));
    assert!(!s.hit((4., 10.), (4., 20.), 1.));
    s.tool = Tool::Arrow;
    assert_eq!(s.path().len(), 5);
    assert!(s.hit((10., 20.), (10., 20.), 1.));
    s.tool = Tool::Pen;
    assert!(s.hit((0., 9.), (1., 11.), 0.))
}

#[core::prelude::v1::test]
fn stroke_world_roundtrip() {
    let mut st = CanvasState {
        active: Some(Board {
            nodes: vec![],
            edges: vec![],
            groups: vec![],
            recipes: vec![],
            annotations: Default::default(),
            defaults: Default::default(),
            id: "b".into(),
            name: "demo".into(),
            viewport_json: "{}".into(),
            global_grayscale: false,
            items: vec![],
        }),
        view: View {
            x: 20.,
            y: 10.,
            k: 2.,
        },
        ..Default::default()
    };
    st.ink.tool = Tool::Pen;
    st.point = (20., 10.);
    st.draw(true);
    st.point = (220., 210.);
    st.draw(false);
    st.commit_ink();
    let i = &st.active.as_ref().unwrap().items[0];
    assert_eq!(i.kind, "stroke");
    assert_eq!(
        serde_json::from_str::<Stroke>(&i.note_text).unwrap().points,
        vec![(0., 0.), (100., 100.)]
    );
    st.view = View::default();
    st.ink.tool = Tool::Erase;
    st.point = (0., 90.);
    st.draw(true);
    assert_eq!(st.active.as_ref().unwrap().items.len(), 1);
    st.point = (100., 10.);
    st.draw(false);
    st.commit_ink();
    assert!(st.active.unwrap().items.is_empty())
}

pub(super) fn hit(i: &BoardItem, p: P, r: f64) -> bool {
    i.kind == "stroke" && serde_json::from_str::<Stroke>(&i.note_text).is_ok_and(|s| s.hit(p, p, r))
}
pub(super) fn translate(i: &mut BoardItem, dx: f64, dy: f64) {
    transform(i, dx, dy, 1.)
}
pub(super) fn transform(i: &mut BoardItem, dx: f64, dy: f64, k: f64) {
    if let Ok(mut s) = serde_json::from_str::<Stroke>(&i.note_text) {
        s.width *= k;
        for p in &mut s.points {
            p.0 = i.x + dx + (p.0 - i.x) * k;
            p.1 = i.y + dy + (p.1 - i.y) * k;
        }
        if let Ok(raw) = serde_json::to_string(&s) {
            i.note_text = raw;
            i.x += dx;
            i.y += dy;
        }
    }
}

#[cfg(test)]
mod raster_tests {
    use super::*;
    fn pen(points: Vec<P>) -> Stroke {
        Stroke {
            tool: Tool::Pen,
            width: 6.,
            color: 0xff0022,
            points,
        }
    }

    #[core::prelude::v1::test]
    fn round_caps() {
        let stroke = pen(vec![(8.5, 8.5), (20.5, 8.5)]);
        let tile = stroke.raster(View::default(), 32, 20, 1.).unwrap();
        let alpha = |x: u32, y: u32| tile.pixels.get_pixel(x - tile.left, y - tile.top)[3];
        assert_eq!(alpha(6, 8), 255);
        assert!((1..255).contains(&alpha(5, 8)));
        assert_eq!(alpha(5, 5), 0);
        assert_eq!(alpha(5, 8), alpha(23, 8));
    }

    #[core::prelude::v1::test]
    fn diagonal_coverage() {
        let tile = pen(vec![(0., 0.), (32., 32.)])
            .raster(View::default(), 32, 32, 1.)
            .unwrap();
        let alpha = |x| tile.pixels.get_pixel(x, 12)[3];
        assert_eq!(alpha(15), 255);
        assert!(alpha(15) > alpha(16) && alpha(16) > alpha(17) && alpha(17) > 0);
        assert_eq!(alpha(18), 0);
    }

    #[core::prelude::v1::test]
    fn smoothing_preserves_ends() {
        let s = pen(vec![(0., 0.), (4., 10.), (8., 0.)]);
        let path = s.path();
        assert_eq!(path.first(), s.points.first());
        assert_eq!(path.last(), s.points.last());
        assert!(path.len() > 3 && path.iter().all(|p| p.1 < 10.));
    }

    #[core::prelude::v1::test]
    fn clip_before_allocating() {
        let v = View {
            x: 0.,
            y: 0.,
            k: 1e8,
        };
        let s = pen(vec![(-100., -100.), (100., 100.)]);
        let tile = s.raster(v, 80, 60, 2.).unwrap();
        assert_eq!(tile.pixels.dimensions(), (80, 60));
        assert!(
            pen(vec![(10., 10.), (20., 20.)])
                .raster(v, 80, 60, 2.)
                .is_none()
        );
    }
}
