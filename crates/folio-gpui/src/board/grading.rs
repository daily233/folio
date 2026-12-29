use super::*;
use crate::grade::{Grade, hsv};
use std::sync::OnceLock;
use studio_panel::{badge, card, cta, shell, title, track};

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
fn span(n: usize) -> f32 {
    if n == 3 { 4. } else { 1. }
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
        } else {
            *g.slider(self.n) = if reset {
                0.
            } else {
                x.clamp(-1., 1.) * span(self.n)
            }
        }
    }
}
impl Studio {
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
    track(target(n, false, cx), (val / span(n) + 1.) * 0.5, true)
}
pub(super) fn panel(i: &BoardItem, cx: &Context<Studio>) -> impl IntoElement + use<> {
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
                .child(badge(format!("{:+.2}", t.master))),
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
                .child(
                    bar()
                        .justify_between()
                        .child(name)
                        .child(badge(format!("{val:+.2}"))),
                )
                .child(slider(id, val, cx)),
        )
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
            .child(root),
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
