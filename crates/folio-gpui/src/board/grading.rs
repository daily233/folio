use super::*;
use crate::grade::{Grade, hsv};
use std::sync::OnceLock;

pub(super) const WIDTH: f32 = 316.;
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
    let x = (val / span(n) + 1.) * 0.5;
    target(n, false, cx)
        .w_full()
        .h(px(20.))
        .flex_shrink_0()
        .child(
            div()
                .absolute()
                .top(px(9.))
                .w_full()
                .h(px(3.))
                .bg(rgb(0x535463))
                .rounded_full(),
        )
        .child(
            div()
                .absolute()
                .top(px(7.))
                .left(relative(0.5))
                .h(px(7.))
                .w(px(1.))
                .bg(rgb(0xafb3c7)),
        )
        .child(
            div()
                .absolute()
                .top(px(5.))
                .left(relative(x))
                .ml(px(-5.))
                .size(px(11.))
                .rounded_full()
                .bg(rgb(0x94ddff)),
        )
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
                .child(format!("{:+.2}", t.master)),
        )
    }
    let mut root = stack()
        .id("grade-panel")
        .w(px(WIDTH))
        .h_full()
        .overflow_y_scroll()
        .flex_shrink_0()
        .bg(rgb(0x1d1d25))
        .p_3()
        .gap_3()
        .text_xs()
        .child(
            bar()
                .justify_between()
                .child(ui::heading("调色盘"))
                .child(button("close-grade", "×", cx, |s, _, _| {
                    s.board.grading = None
                })),
        )
        .child(wheels);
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
                        .child(format!("{val:+.2}")),
                )
                .child(slider(id, val, cx)),
        )
    }
    root.child(
        bar()
            .justify_between()
            .child(button("reset-grade", "重置调色", cx, |s, _, _| {
                if let Some(i) = s.board.current_mut() {
                    i.grade_json = None;
                    s.save_board()
                }
            }))
            .child(
                button("copy-grade", "复制无损原图", cx, |s, _, _| {
                    if let Some(a) = s.selected_asset() {
                        s.copy_asset(&a, true)
                    }
                })
                .bg(rgb(0x285579)),
            ),
    )
    .child(
        div()
            .text_color(rgb(0x9999aa))
            .child("双击色轮或滑块复位 · 仅作用于当前画布图片"),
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
