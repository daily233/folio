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
    mode: DragMode,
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
        match self.mode {
            DragMode::Wheel(n) => {
                let y = -norm(delta.y, self.bounds.size.height);
                let k = x.hypot(y).max(1.);
                let wheel = g.wheel(n);
                (wheel.x, wheel.y) = if reset { (0., 0.) } else { (x / k, y / k) }
            }
            DragMode::Mask {
                handle,
                start,
                initial,
            } => {
                g.mask = Some(handle.apply(initial, self.bounds, start, p));
            }
            DragMode::Slider(n) => {
                let (min, max) = range(n);
                *g.slider(n) = if reset {
                    *Grade::default().slider(n)
                } else {
                    min + (max - min) * ((x + 1.) / 2.).clamp(0., 1.)
                };
            }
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
                    mode: if wheel {
                        DragMode::Wheel(n)
                    } else {
                        DragMode::Slider(n)
                    },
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
    scroll: &ScrollHandle,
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
        scroll,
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
        mode: DragMode::Wheel(1),
        bounds: Bounds::new(point(px(10.), px(20.)), size(px(100.), px(100.))),
    };
    let p = point(px(200.), px(70.));
    d.apply(&mut g, p, false);
    assert_eq!(g.gamma.x, 1.);
    d.apply(&mut g, p, true);
    assert_eq!(g, Grade::default());
    d.mode = DragMode::Slider(3);
    d.apply(&mut g, p, false);
    assert_eq!(g.exposure, 4.)
}

#[derive(Clone, Copy)]
enum DragMode {
    Wheel(usize),
    Slider(usize),
    Mask {
        handle: Handle,
        start: Point<Pixels>,
        initial: GradeMask,
    },
}
#[derive(Clone, Copy)]
enum Handle {
    Move,
    ResizeX(f32),
    ResizeY(f32),
    Scale,
    Rotate,
    Direction,
}
impl Handle {
    fn apply(
        self,
        mut m: GradeMask,
        b: Bounds<Pixels>,
        start: Point<Pixels>,
        p: Point<Pixels>,
    ) -> GradeMask {
        // The renderer rotates in normalized image coordinates. Use the same
        // space for pointer vectors, always relative to the mouse-down snapshot.
        let vector = |p: Point<Pixels>| {
            let d = p - b.origin;
            (
                f32::from(d.x) / f32::from(b.size.width).max(1.) - m.cx,
                f32::from(d.y) / f32::from(b.size.height).max(1.) - m.cy,
            )
        };
        let (u, v) = vector(start);
        let (x, y) = vector(p);
        let (dx, dy) = (x - u, y - v);
        let (sin, cos) = m.angle.to_radians().sin_cos();
        match self {
            Self::Move => {
                m.cx = (m.cx + dx).clamp(0., 1.);
                m.cy = (m.cy + dy).clamp(0., 1.);
            }
            Self::ResizeX(sign) => m.rx = (m.rx + sign * (dx * cos + dy * sin)).clamp(0.02, 1.),
            Self::ResizeY(sign) => m.ry = (m.ry + sign * (dy * cos - dx * sin)).clamp(0.02, 1.),
            Self::Scale => {
                let ratio = (x.hypot(y) / u.hypot(v).max(1e-6))
                    .clamp(0.02 / m.rx.min(m.ry), 1. / m.rx.max(m.ry));
                m.rx *= ratio;
                m.ry *= ratio;
            }
            Self::Rotate | Self::Direction => {
                if x.hypot(y) > 1e-6 {
                    let delta = (y.atan2(x) - v.atan2(u)).to_degrees();
                    m.angle = (m.angle + delta + 180.).rem_euclid(360.) - 180.;
                }
                if matches!(self, Self::Direction) {
                    m.feather = (m.feather + (x.hypot(y) - u.hypot(v)) / m.rx).clamp(0., 1.);
                }
            }
        }
        m
    }
}
pub(super) fn outline(mut card: Div, item: &BoardItem, cx: &Context<Studio>) -> Div {
    let Some(m) = Grade::parse(item.grade_json.as_deref())
        .mask
        .filter(|m| m.show_outline)
    else {
        return card;
    };
    let region = Region::default();
    let painted = region.clone();
    let (sin, cos) = m.angle.to_radians().sin_cos();
    let local = move |x: f32, y: f32| {
        (
            m.cx + x * m.rx * cos - y * m.ry * sin,
            m.cy + x * m.rx * sin + y * m.ry * cos,
        )
    };
    let linear = m.shape == Shape::Linear;
    // Extend the transformed axis by a fixed screen distance, even on
    // wide cards where the screen angle differs from the image angle.
    let (base, dx, dy) = if linear {
        (local(m.feather, 0.), cos, sin)
    } else {
        (local(0., -1.), sin, -cos)
    };
    let (dx, dy) = (dx * item.width as f32, dy * item.height as f32);
    let length = 22. / dx.hypot(dy).max(f32::EPSILON);
    let offset = point(px(dx * length), px(dy * length));
    card = card.child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                painted.set(bounds);
                let screen = |(x, y): (f32, f32)| {
                    bounds.origin + point(bounds.size.width * x, bounds.size.height * y)
                };
                let mut draw = |points: Vec<(f32, f32)>, color| {
                    let mut path = PathBuilder::stroke(px(1.25));
                    path.move_to(screen(points[0]));
                    for p in points.into_iter().skip(1) {
                        path.line_to(screen(p));
                    }
                    if let Ok(line) = path.build() {
                        window.paint_path(line, rgba(color));
                    }
                };
                let shape = |r: f32| match m.shape {
                    Shape::Rect => [(-r, -r), (r, -r), (r, r), (-r, r), (-r, -r)]
                        .map(|(x, y)| local(x, y))
                        .to_vec(),
                    Shape::Ellipse => (0..=128)
                        .map(|n| {
                            let (y, x) = (n as f32 * std::f32::consts::TAU / 128.).sin_cos();
                            local(x * r, y * r)
                        })
                        .collect(),
                    Shape::Linear => vec![local(r, -2. / m.ry), local(r, 2. / m.ry)],
                };
                draw(shape(if linear { 0. } else { 1. }), 0x7dd3fccc);
                if m.feather > 0.01 {
                    if linear {
                        for r in [-m.feather, m.feather] {
                            draw(shape(r), 0x7dd3fc55);
                        }
                    } else {
                        draw(shape(1. + m.feather), 0x7dd3fc55);
                    }
                }
                let mut stem = PathBuilder::stroke(px(1.));
                stem.move_to(screen(if linear { local(0., 0.) } else { base }));
                stem.line_to(screen(base) + offset);
                if let Ok(line) = stem.build() {
                    window.paint_path(line, rgba(0x7dd3fccc));
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full(),
    );
    let zero = point(px(0.), px(0.));
    let mut handles = vec![];
    if !linear {
        for sign in [-1., 1.] {
            handles.push((Handle::ResizeX(sign), local(sign, 0.), zero));
            handles.push((Handle::ResizeY(sign), local(0., sign), zero));
        }
        let r = if m.shape == Shape::Rect {
            1.
        } else {
            std::f32::consts::FRAC_1_SQRT_2
        };
        handles.push((Handle::Scale, local(r, r), zero));
    }
    handles.push((
        if linear {
            Handle::Direction
        } else {
            Handle::Rotate
        },
        base,
        offset,
    ));
    handles.push((Handle::Move, local(0., 0.), zero));
    for (handle, (x, y), offset) in handles {
        let region = region.clone();
        let radius = if matches!(handle, Handle::Move) {
            6.
        } else {
            5.
        };
        card = card.child(
            div()
                .absolute()
                .left(relative(x))
                .top(relative(y))
                .ml(offset.x - px(radius))
                .mt(offset.y - px(radius))
                .size(px(2. * radius))
                .occlude()
                .when(
                    matches!(handle, Handle::Move | Handle::Rotate | Handle::Direction),
                    |d| d.rounded_full(),
                )
                .bg(rgba(0x0f172acc))
                .border_2()
                .border_color(rgb(0x7dd3fc))
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        w.focus(&s.focus);
                        s.board.grade_drag = Some(Drag {
                            mode: DragMode::Mask {
                                handle,
                                start: e.position,
                                initial: m,
                            },
                            bounds: region.get(),
                        });
                        cx.notify();
                    }),
                ),
        );
    }
    card
}

#[core::prelude::v1::test]
fn mask_handles_on_non_square_card() {
    let b = Bounds::new(point(px(10.), px(20.)), size(px(800.), px(400.)));
    let m = GradeMask {
        angle: 90.,
        rx: 0.2,
        ry: 0.3,
        ..Default::default()
    };
    let drag = |h: Handle, x: f32, y: f32, a: f32, c: f32| {
        h.apply(m, b, point(px(x), px(y)), point(px(a), px(c)))
    };
    let near = |v: f32, w: f32| assert!((v - w).abs() < 0.0001, "{v} != {w}");
    let moved = drag(Handle::Move, 413., 222., 493., 182.);
    near(moved.cx, 0.6);
    near(moved.cy, 0.4);
    near(drag(Handle::ResizeX(1.), 410., 300., 410., 340.).rx, 0.3);
    near(drag(Handle::ResizeY(1.), 170., 220., 90., 220.).ry, 0.4);
    let scaled = drag(Handle::Scale, 170., 300., 50., 340.);
    near(scaled.rx, 0.3);
    near(scaled.ry, 0.45);
    near(drag(Handle::Rotate, 650., 220., 410., 100.).angle, 0.);
    let linear = drag(Handle::Direction, 410., 260., 530., 220.);
    near(linear.angle, 0.);
    near(linear.feather, 0.5);
}
