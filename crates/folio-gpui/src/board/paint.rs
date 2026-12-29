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
            return vec![a, (a.0 + 0.1, a.1)];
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
            _ => self.points.clone(),
        }
    }
    fn hit(&self, a: P, b: P, r: f64) -> bool {
        self.path()
            .windows(2)
            .any(|p| intersects(a, b, p[0], p[1], r + self.width / 2.))
    }
    fn render(&self, v: View) -> impl IntoElement + use<> {
        let points = self.path();
        let color = self.color;
        let width = coord(self.width * v.k).max(px(0.65));
        canvas(
            |_, _, _| (),
            move |bounds, _, w, _| {
                let screen =
                    |(x, y): P| bounds.origin + point(coord(x * v.k + v.x), coord(y * v.k + v.y));
                let mut path = PathBuilder::stroke(width);
                if let Some((a, rest)) = points.split_first() {
                    path.move_to(screen(*a));
                    for p in rest {
                        path.line_to(screen(*p))
                    }
                    if let Ok(p) = path.build() {
                        w.paint_path(p, rgb(color))
                    }
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }
}
pub(super) fn render(i: &BoardItem, v: View) -> impl IntoElement + use<> {
    serde_json::from_str::<Stroke>(&i.note_text)
        .unwrap_or_default()
        .render(v)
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
                if distance(last, p, p) * self.view.k >= 0.7 {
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
        area = area.child(ink.draft.render(st.view))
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
        hud::toolbar("ink")
            .left_2()
            .top_2()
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
