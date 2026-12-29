use super::*;
use crate::grade::{Grade, GradeMask, Shape, hsv};
use std::sync::OnceLock;
use studio_panel::{card, cta, number, shell, title, track};

fn disk() -> Arc<RenderImage> {
    static DISK: OnceLock<Arc<RenderImage>> = OnceLock::new();
    DISK.get_or_init(|| {
        let pixels = image::RgbaImage::from_fn(320, 320, |x, y| {
            let (x, y) = ((x as f32 - 159.5) / 160., (159.5 - y as f32) / 160.);
            let alpha = ((1. - x.hypot(y)) * 160. + 0.5).clamp(0., 1.);
            let [r, g, b] = hsv(x, y).map(|v| (v * 255.).round() as u8);
            image::Rgba([b, g, r, (alpha * 255.) as u8])
        });
        Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
    })
    .clone()
}
#[derive(Clone, Copy)]
pub(super) struct Drag {
    wheel: bool,
    n: usize,
    bounds: Bounds<Pixels>,
}
pub(super) fn range(n: usize) -> (f32, f32) {
    match n {
        3 => (-4., 4.),
        0..=7 => (-1., 1.),
        10 | 11 => (0.02, 1.),
        12 => (-180., 180.),
        _ => (0., 1.),
    }
}
impl Drag {
    fn apply(self, g: &mut Grade, p: Point<Pixels>, reset: bool) {
        let delta = p - self.bounds.origin;
        let norm = |d: Pixels, len: Pixels| 2. * f32::from(d) / f32::from(len).max(1.) - 1.;
        let x = norm(delta.x, self.bounds.size.width);
        if self.wheel {
            let y = -norm(delta.y, self.bounds.size.height);
            let k = x.hypot(y).max(1.);
            let wheel = g.wheel(self.n);
            (wheel.x, wheel.y) = if reset { (0., 0.) } else { (x / k, y / k) }
        } else if self.n == 14 {
            if let Some(m) = &mut g.mask {
                m.cx = ((x + 1.) / 2.).clamp(0., 1.);
                m.cy = ((norm(delta.y, self.bounds.size.height) + 1.) / 2.).clamp(0., 1.);
            }
        } else {
            let (min, max) = range(self.n);
            *g.slider(self.n) = if reset {
                *Grade::default().slider(self.n)
            } else {
                min + (max - min) * ((x + 1.) / 2.).clamp(0., 1.)
            };
        }
    }
}
impl Studio {
    fn edit_mask(&mut self, edit: impl FnOnce(&mut Option<GradeMask>)) {
        if let Some(i) = self.board.current_mut() {
            let mut g = Grade::parse(i.grade_json.as_deref());
            edit(&mut g.mask);
            i.grade_json = g.encode();
            self.save_board();
        }
    }

    pub(crate) fn grade_motion(&mut self, p: Point<Pixels>, reset: bool, cx: &mut Context<Self>) {
        if let Some(drag) = self.board.grade_drag
            && let Some(item) = self
                .board
                .current_mut()
                .filter(|i| matches!(i.kind.as_str(), "image" | "video"))
        {
            let mut g = Grade::parse(item.grade_json.as_deref());
            drag.apply(&mut g, p, reset);
            item.grade_json = g.encode();
            cx.notify()
        }
    }
}
fn target(n: usize, wheel: bool, cx: &Context<Studio>) -> Div {
    let region = Region::default();
    div()
        .relative()
        .cursor_pointer()
        .child(measure(region.clone()))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                cx.stop_propagation();
                w.focus(&s.focus);
                s.board.grade_drag = Some(Drag {
                    wheel,
                    n,
                    bounds: region.get(),
                });
                s.grade_motion(e.position, e.click_count == 2, cx)
            }),
        )
}

fn slider(n: usize, val: f32, cx: &Context<Studio>) -> Div {
    let (min, max) = range(n);
    track(target(n, false, cx), (val - min) / (max - min), min < 0.)
}
pub(super) fn panel(
    i: &BoardItem,
    numeric: Option<&studio_panel::Numeric>,
    cx: &Context<Studio>,
) -> impl IntoElement + use<> {
    let mut g = Grade::parse(i.grade_json.as_deref());
    let mut wheels = bar().justify_between().flex_shrink_0();
    for (n, label) in ["Lift 暗部", "Gamma 中间调", "Gain 高光"]
        .into_iter()
        .enumerate()
    {
        let t = *g.wheel(n);
        let disk = target(n, true, cx)
            .size(px(84.))
            .child(img(disk()).size_full())
            .child(
                div()
                    .absolute()
                    .size_full()
                    .rounded_full()
                    .border_1()
                    .border_color(rgba(0xffffff48)),
            )
            .children(
                [
                    (42., 0., 1., 7.),
                    (42., 77., 1., 7.),
                    (0., 42., 7., 1.),
                    (77., 42., 7., 1.),
                ]
                .map(|(x, y, w, h)| {
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .w(px(w))
                        .h(px(h))
                        .bg(rgba(0xffffff99))
                }),
            )
            .child(
                div()
                    .absolute()
                    .left(px(37. + 42. * t.x))
                    .top(px(37. - 42. * t.y))
                    .size(px(10.))
                    .rounded_full()
                    .border_2()
                    .border_color(rgb(0x13131b))
                    .child(
                        div()
                            .size_full()
                            .rounded_full()
                            .border_1()
                            .border_color(rgb(0xffffff)),
                    ),
            );
        wheels = wheels.child(
            stack()
                .w(px(86.))
                .items_center()
                .gap_2()
                .child(label)
                .child(disk)
                .child(slider(n, t.master, cx))
                .child(number(numeric, false, n, format!("{:+.2}", t.master), cx)),
        )
    }
    let mut root = card("一级调色");
    for (n, name) in ["曝光 EV", "对比度", "饱和度", "色温", "色调"]
        .into_iter()
        .enumerate()
    {
        let id = n + 3;
        let val = *g.slider(id);
        root = root.child(
            stack()
                .flex_shrink_0()
                .child(bar().justify_between().child(name).child(number(
                    numeric,
                    false,
                    id,
                    format!("{val:+.2}"),
                    cx,
                )))
                .child(slider(id, val, cx)),
        )
    }

    let mut mask = card("调色蒙版");
    let mut shapes = studio_panel::segments();
    for (label, shape) in [
        ("无", None),
        ("椭圆", Some(Shape::Ellipse)),
        ("矩形", Some(Shape::Rect)),
        ("渐变", Some(Shape::Linear)),
    ] {
        shapes = shapes.child(studio_panel::segment(
            button(label, label, cx, move |s, _, _| {
                s.edit_mask(|v| {
                    *v = shape.map(|shape| GradeMask {
                        shape,
                        ..v.unwrap_or_default()
                    })
                })
            }),
            g.mask.map(|m| m.shape) == shape,
        ));
    }
    mask = mask.child(shapes);
    if let Some(m) = g.mask {
        for (label, checked, outline) in [
            ("反选蒙版", m.invert, false),
            ("显示参考框", m.show_outline, true),
        ] {
            mask = mask.child(
                button(label, label, cx, move |s, _, _| {
                    s.edit_mask(|v| {
                        if let Some(m) = v {
                            if outline {
                                m.show_outline ^= true
                            } else {
                                m.invert ^= true
                            }
                        }
                    })
                })
                .justify_between()
                .child(studio_panel::toggle(checked)),
            );
        }
        for (idx, name) in ["位置 X", "位置 Y", "宽度", "高度", "旋转", "羽化"]
            .into_iter()
            .enumerate()
        {
            let n = idx + 8;
            let val = *g.slider(n);
            mask = mask.child(
                stack()
                    .flex_shrink_0()
                    .child(bar().justify_between().child(name).child(number(
                        numeric,
                        false,
                        n,
                        format!("{val:.2}"),
                        cx,
                    )))
                    .child(slider(n, val, cx)),
            );
        }
    }
    let header = bar()
        .child(title("palette", "调色盘"))
        .child(button("reset-grade", "重置", cx, |s, _, _| {
            if let Some(i) = s.board.current_mut() {
                i.grade_json = None;
                s.save_board()
            }
        }))
        .child(
            button("close-grade", "", cx, |s, _, _| s.board.grading = None).child(icon("close")),
        );
    let footer = stack()
        .child(bar().child(cta(
            button("copy-grade", "", cx, |s, _, _| {
                if let Some(a) = s.selected_asset() {
                    s.copy_asset(&a, true)
                }
            }),
            "copy",
            "复制无损原图",
            true,
        )))
        .child(ui::heading("双击色轮或滑块单项复位"));
    shell(
        header,
        stack()
            .child(card("三色轮 · 三级校色").child(wheels))
            .child(root)
            .child(mask),
        footer,
        "grade-panel",
    )
}
#[core::prelude::v1::test]
fn drag_limits() {
    let mut g = Grade::default();
    let mut d = Drag {
        wheel: true,
        n: 1,
        bounds: Bounds::new(point(px(10.), px(20.)), size(px(100.), px(100.))),
    };
    let p = point(px(200.), px(70.));
    d.apply(&mut g, p, false);
    assert_eq!(g.gamma.x, 1.);
    d.apply(&mut g, p, true);
    assert_eq!(g, Grade::default());
    d.wheel = false;
    d.n = 3;
    d.apply(&mut g, p, false);
    assert_eq!(g.exposure, 4.)
}

pub(super) fn outline(card: Div, item: &BoardItem, cx: &Context<Studio>) -> Div {
    let Some(m) = Grade::parse(item.grade_json.as_deref())
        .mask
        .filter(|m| m.show_outline)
    else {
        return card;
    };
    let region = Region::default();
    card.child(measure(region.clone()))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let (sin, cos) = m.angle.to_radians().sin_cos();
                    let screen = |(x, y): (f32, f32)| {
                        bounds.origin
                            + point(
                                bounds.size.width * (m.cx + x * m.rx * cos - y * m.ry * sin),
                                bounds.size.height * (m.cy + x * m.rx * sin + y * m.ry * cos),
                            )
                    };
                    let points: Vec<_> = match m.shape {
                        Shape::Rect => vec![(-1., -1.), (1., -1.), (1., 1.), (-1., 1.), (-1., -1.)],
                        Shape::Linear => vec![(0., -1.), (0., 1.)],
                        Shape::Ellipse => (0..=128)
                            .map(|n| {
                                let a = n as f32 * std::f32::consts::TAU / 128.;
                                (a.cos(), a.sin())
                            })
                            .collect(),
                    };
                    let mut path = PathBuilder::stroke(px(1.25));
                    path.move_to(screen(points[0]));
                    for &p in &points[1..] {
                        path.line_to(screen(p));
                    }
                    if m.shape == Shape::Linear {
                        for x in [-m.feather, m.feather] {
                            path.move_to(screen((x, -1.)));
                            path.line_to(screen((x, 1.)));
                        }
                    }
                    if let Ok(line) = path.build() {
                        window.paint_path(line, rgba(0xe0f2fecc));
                    }
                },
            )
            .absolute()
            .inset_0()
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .left(relative(m.cx))
                .top(relative(m.cy))
                .ml(px(-6.))
                .mt(px(-6.))
                .size(px(12.))
                .rounded_full()
                .bg(rgba(0x0f172acc))
                .border_2()
                .border_color(rgb(0x7dd3fc))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        w.focus(&s.focus);
                        s.board.grade_drag = Some(Drag {
                            wheel: false,
                            n: 14,
                            bounds: region.get(),
                        })
                    }),
                ),
        )
}
