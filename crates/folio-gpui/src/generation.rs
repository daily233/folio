use super::*;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};

pub struct Job {
    pub stop: Arc<AtomicBool>,
    pub stage: Option<&'static str>,
    started_at: Instant,
    done: u8,
    total: u8,
}
impl Job {
    pub fn new(stop: Arc<AtomicBool>, done: u8, total: u8) -> Self {
        Self {
            stop,
            stage: None,
            started_at: Instant::now(),
            done,
            total: total.max(1),
        }
    }
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release)
    }
    pub fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    pub fn advance(&mut self) {
        self.done = self.done.saturating_add(1);
        self.started_at = Instant::now();
    }
    pub fn view(&self, cx: &Context<Studio>, cancel: impl Fn(&mut Studio) + 'static) -> Div {
        let secs = self.started_at.elapsed().as_secs_f32();
        let value = fraction(self.done, self.total, secs);
        let label = if self.cancelled() {
            "正在停止…".into()
        } else if let Some(stage) = self.stage {
            stage.into()
        } else {
            format!(
                "生成中 {}/{} · {:.0}% · {}s",
                self.done.saturating_add(1).min(self.total),
                self.total,
                value * 100.,
                secs as u64
            )
        };
        stack()
            .w_full()
            .gap_2()
            .rounded_lg()
            .bg(rgba(0x10121adc))
            .p_3()
            .text_xs()
            .line_height(px(18.))
            .child(
                bar().child(div().flex_1().min_w_0().child(label)).child(
                    button("stop-render", "取消", cx, move |s, _, _| cancel(s))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .h(px(24.))
                        .bg(rgb(0x343946)),
                ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(5.))
                    .rounded_full()
                    .bg(rgb(0x343846))
                    .child(
                        div()
                            .h_full()
                            .w(relative(value))
                            .rounded_full()
                            .bg(linear_gradient(
                                90.,
                                linear_color_stop(rgb(0x309be6), 0.),
                                linear_color_stop(rgb(0x8be4ff), 1.),
                            )),
                    ),
            )
    }
}
fn folio_f_contour() -> Vec<(f32, f32)> {
    // Rounded Folio 'F' silhouette normalized to a 48x48 viewBox (no colored outer box).
    let corners: [(f32, f32); 10] = [
        (14.5, 9.2),
        (35.5, 9.2),
        (35.5, 17.2),
        (22.2, 17.2),
        (22.2, 21.6),
        (32.2, 21.6),
        (32.2, 29.2),
        (22.2, 29.2),
        (22.2, 38.8),
        (14.5, 38.8),
    ];
    let n = corners.len();
    let mut pts = Vec::with_capacity(n * 5);
    for i in 0..n {
        let prev = corners[(i + n - 1) % n];
        let curr = corners[i];
        let next = corners[(i + 1) % n];
        let (dx1, dy1) = (curr.0 - prev.0, curr.1 - prev.1);
        let (dx2, dy2) = (next.0 - curr.0, next.1 - curr.1);
        let len1 = dx1.hypot(dy1).max(1e-4);
        let len2 = dx2.hypot(dy2).max(1e-4);
        let r = 1.6_f32.min(len1 * 0.35).min(len2 * 0.35);
        let p0 = (curr.0 - dx1 / len1 * r, curr.1 - dy1 / len1 * r);
        let p1 = (curr.0 + dx2 / len2 * r, curr.1 + dy2 / len2 * r);
        for s in 0..=4 {
            let t = s as f32 / 4.;
            let u = 1. - t;
            let x = u * u * p0.0 + 2. * u * t * curr.0 + t * t * p1.0;
            let y = u * u * p0.1 + 2. * u * t * curr.1 + t * t * p1.1;
            pts.push((x / 48., y / 48.));
        }
    }
    pts
}

fn resample_closed(pts: &[(f32, f32)], count: usize) -> Vec<(f32, f32)> {
    let n = pts.len();
    if n < 2 || count == 0 {
        return vec![];
    }
    let mut cum = Vec::with_capacity(n + 1);
    cum.push(0.0_f32);
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        cum.push(cum[i] + (b.0 - a.0).hypot(b.1 - a.1));
    }
    let total = *cum.last().unwrap_or(&1.);
    if total <= 1e-5 {
        return vec![pts[0]; count];
    }
    let mut out = Vec::with_capacity(count);
    let mut seg = 0;
    for k in 0..count {
        let target = total * (k as f32 / count as f32);
        while seg + 1 < n && cum[seg + 1] < target {
            seg += 1;
        }
        let seg_len = (cum[seg + 1] - cum[seg]).max(1e-6);
        let t = ((target - cum[seg]) / seg_len).clamp(0., 1.);
        let a = pts[seg];
        let b = pts[(seg + 1) % n];
        out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
    }
    out
}

pub(crate) fn folio_backdrop(scale: f32, animating: bool, secs: f32) -> Div {
    div().absolute().inset_0().child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let w = f32::from(bounds.size.width);
                let h = f32::from(bounds.size.height);
                if w < 12. || h < 12. {
                    return;
                }
                let side = (w.min(h) * 0.48).clamp(44. * scale.max(0.4), 136. * scale.max(0.5));
                let ox = f32::from(bounds.origin.x) + (w - side) * 0.5;
                let oy = f32::from(bounds.origin.y) + (h - side) * 0.46;
                let to_pt = |(u, v): (f32, f32)| point(px(ox + u * side), px(oy + v * side));
                let contour = folio_f_contour();
                if contour.len() < 3 {
                    return;
                }
                // Monochrome dark engraved 'F' fill (no bright color, no outer square).
                let mut fill_path = PathBuilder::fill();
                fill_path.move_to(to_pt(contour[0]));
                for &p in &contour[1..] {
                    fill_path.line_to(to_pt(p));
                }
                fill_path.close();
                if let Ok(built) = fill_path.build() {
                    let fill_alpha = if animating {
                        let breath = 0.5 + 0.5 * (secs * std::f32::consts::TAU / 2.6).sin();
                        (14. + breath * 10.) as u32
                    } else {
                        16
                    };
                    window.paint_path(built, rgba(0xffffff00 | fill_alpha));
                }
                // Subtle monochrome base outline.
                let base_w = (side / 64.).clamp(0.85, 1.5);
                let mut outline = PathBuilder::stroke(px(base_w));
                outline.move_to(to_pt(contour[0]));
                for &p in &contour[1..] {
                    outline.line_to(to_pt(p));
                }
                outline.line_to(to_pt(contour[0]));
                if let Ok(built) = outline.build() {
                    window.paint_path(built, rgba(if animating { 0xffffff24 } else { 0xffffff20 }));
                }
                if !animating {
                    return;
                }
                // Flowing breathing light traveling smoothly along the 'F' perimeter.
                let ring = resample_closed(&contour, 144);
                let total = ring.len();
                let phase = (secs / 2.6).rem_euclid(1.0);
                let breath = 0.58 + 0.42 * (0.5 + 0.5 * (secs * std::f32::consts::TAU / 2.6).sin());
                for (offset, strength) in [(0.0_f32, 1.0_f32), (0.5_f32, 0.34_f32)] {
                    let head = ((phase + offset).rem_euclid(1.0) * total as f32) as usize;
                    let span = (total as f32 * 0.28) as usize;
                    for step in 0..span {
                        let t = step as f32 / span.max(1) as f32;
                        // Smooth bell taper peaking near the leading front of the light ribbon.
                        let envelope = (std::f32::consts::PI * t).sin().powf(1.35);
                        let intensity = envelope * breath * strength;
                        if intensity < 0.03 {
                            continue;
                        }
                        let i0 = (head + total - span + step) % total;
                        let i1 = (i0 + 1) % total;
                        let p0 = to_pt(ring[i0]);
                        let p1 = to_pt(ring[i1]);
                        // Soft outer mist halo.
                        let halo_a = (intensity * 110.).clamp(0., 255.) as u32;
                        let mut halo = PathBuilder::stroke(px((base_w * 3.4).max(2.4)));
                        halo.move_to(p0);
                        halo.line_to(p1);
                        if let Ok(seg) = halo.build() {
                            window.paint_path(seg, rgba(0xd8e8ff00 | halo_a));
                        }
                        // Crisp cold-white core flow along 'F'.
                        let core_a = (intensity * 225.).clamp(0., 255.) as u32;
                        let mut core = PathBuilder::stroke(px((base_w * 1.45).max(1.2)));
                        core.move_to(p0);
                        core.line_to(p1);
                        if let Ok(seg) = core.build() {
                            window.paint_path(seg, rgba(0xf4f8ff00 | core_a));
                        }
                    }
                }
            },
        )
        .size_full(),
    )
}

impl Job {
    pub fn canvas_overlay(
        &self,
        scale: f32,
        has_image: bool,
        cx: &Context<Studio>,
        cancel: impl Fn(&mut Studio) + 'static,
    ) -> Div {
        let secs = self.started_at.elapsed().as_secs_f32();
        let value = fraction(self.done, self.total, secs);
        let status = if self.cancelled() {
            "正在停止…".into()
        } else if let Some(stage) = self.stage {
            stage.into()
        } else if self.total > 1 {
            format!(
                "生成中 {}/{}",
                self.done.saturating_add(1).min(self.total),
                self.total
            )
        } else {
            "生成中".into()
        };
        let pct = format!("{:.0}%", value * 100.);
        let elapsed = format!("{}s", secs as u64);
        let dock = stack()
            .absolute()
            .bottom_0()
            .left_0()
            .right_0()
            .px_3()
            .pt_5()
            .pb_2p5()
            .gap_1p5()
            .bg(linear_gradient(
                180.,
                linear_color_stop(rgba(0x10111600), 0.),
                linear_color_stop(rgba(0x101116ea), 0.72),
            ))
            .child(
                bar()
                    .gap_1p5()
                    .text_xs()
                    .child(
                        div()
                            .size(px(6.))
                            .rounded_full()
                            .flex_shrink_0()
                            .bg(rgba(0xe5eeffc8)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_color(rgba(0xf4f6fceb))
                            .font_weight(FontWeight::MEDIUM)
                            .child(status),
                    )
                    .child(div().text_color(rgba(0xffffff55)).child("·"))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgb(0xdbeafe))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(pct),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(rgba(0xffffff70))
                            .child(elapsed),
                    )
                    .child(div().flex_1())
                    .child(
                        button("stop-render", "取消", cx, move |s, _, _| cancel(s))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .h(px(21.))
                            .px_2()
                            .rounded_md()
                            .bg(rgba(0xffffff1a))
                            .hover(|d| d.bg(rgba(0xffffff30)))
                            .text_color(rgba(0xf4f6fcd8)),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(rgba(0xffffff1a))
                    .child(
                        div()
                            .h_full()
                            .w(relative(value))
                            .rounded_full()
                            .bg(linear_gradient(
                                90.,
                                linear_color_stop(rgb(0x5b8def), 0.),
                                linear_color_stop(rgb(0x9fd7ff), 1.),
                            )),
                    ),
            );
        div()
            .absolute()
            .inset_0()
            .when(has_image, |d| d.bg(rgba(0x10111688)))
            .child(folio_backdrop(scale, true, secs))
            .child(dock)
    }
}

fn fraction(done: u8, total: u8, seconds: f32) -> f32 {
    let total = total.max(1);
    if done >= total {
        return 1.;
    }
    let part = 0.06 + 0.86 * (1. - (-seconds.max(0.) / 12.).exp());
    ((done as f32 + part) / total as f32).clamp(0.06, 0.95)
}

pub struct Lightbox {
    pub(crate) effects: media::Effects,
    assets: Vec<Arc<Asset>>,
    index: usize,
    zoom: f32,
    pan: viewer::Pair,
    region: board::Region,
}
impl Lightbox {
    pub(crate) fn imported(&mut self, id: &str, asset: &Arc<Asset>) {
        for a in &mut self.assets {
            if a.id == id {
                *a = asset.clone()
            }
        }
    }
    fn open(assets: Vec<Arc<Asset>>, index: usize) -> Option<Self> {
        (index < assets.len()).then_some(Self {
            effects: Default::default(),
            assets,
            index,
            zoom: 1.,
            pan: Default::default(),
            region: Default::default(),
        })
    }
    pub fn key(&mut self, key: &str) -> bool {
        let len = self.assets.len();
        match key {
            "escape" => return true,
            "left" => self.index = (self.index + len - 1) % len,
            "right" => self.index = (self.index + 1) % len,
            _ => return false,
        }
        self.zoom = 1.;
        self.pan = Default::default();
        false
    }
    fn zoom_at(&mut self, z: f32, p: viewer::Pane) {
        let z = z.clamp(0.5, viewer::MAX);
        self.pan = viewer::zoom_around(self.pan, self.zoom, z, p.cursor, p.size);
        self.zoom = z;
    }
}
pub fn expand(cx: &Context<Studio>, open: impl Fn(&mut Studio) + 'static) -> Stateful<Div> {
    button("expand-output", "", cx, move |s, _, _| open(s))
        .size(px(30.))
        .px_0()
        .justify_center()
        .child(icon("expand-output"))
        .absolute()
        .top_2()
        .right_2()
        .rounded_full()
        .bg(rgba(0x101018cc))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("全屏预览").build(w, cx))
}
impl Studio {
    pub fn preview_outputs(&mut self, assets: Vec<Arc<Asset>>, index: usize) {
        self.lightbox = Lightbox::open(assets, index)
    }
    pub fn lightbox_view(&mut self, w: &Window, cx: &Context<Self>) -> Div {
        let view = self.lightbox.as_ref().unwrap();
        let a = view.assets[view.index].clone();
        let (width, height) = (a.width.unwrap_or(1).max(1), a.height.unwrap_or(1).max(1));
        let size = w.viewport_size();
        let (vw, vh) = (f32::from(size.width), f32::from(size.height));
        let [_, _, cw, ch] = board::crop(view.effects.crop.as_deref().unwrap_or(""));
        let (nw, nh) = (
            (width as f32 * cw as f32).max(1.) / w.scale_factor(),
            (height as f32 * ch as f32).max(1.) / w.scale_factor(),
        );
        let fit = ((vw - 36.).max(1.) / nw).min((vh - 112.).max(1.) / nh);
        let scale = fit * view.zoom;
        let (iw, ih) = (nw * scale, nh * scale);
        let mut photo = div()
            .absolute()
            .left(px((vw - iw) / 2. + view.pan.0))
            .top(px((vh - ih) / 2. + view.pan.1))
            .w(px(iw))
            .h(px(ih));
        let region = view.region.clone();
        let bounds = region.clone();
        let surface = viewer::Surface {
            region,
            fit_size: Some((nw * fit, nh * fit)),
            side: false,
            split: 1.,
            zoom: view.zoom,
            pan: view.pan,
            sources: vec![Some(viewer::Source::File(a.clone(), view.effects.clone()))],
        };
        let (x, y) = ((vw - iw) / 2. + view.pan.0, (vh - ih) / 2. + view.pan.1);
        if let Some(media::Media::Picture(pic)) = self.decoder.effects(
            &a,
            viewer::tier((iw, ih), 1., w.scale_factor()),
            view.effects.clone(),
        ) {
            photo = photo.child(img(pic).size_full().object_fit(ObjectFit::Contain))
        }
        let path = a.abs_path.clone();
        let mut tools = bar()
            .absolute()
            .top_2()
            .left_3()
            .right_3()
            .p_2()
            .rounded_xl()
            .bg(rgba(0x16161ced))
            .text_sm()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().flex_1().min_w_0().truncate().child(a.name.clone()))
            .child(format!("{width} × {height} · {}", a.format.to_uppercase()));
        if view.assets.len() > 1 {
            tools = tools
                .child(
                    button("previous-output", "‹", cx, |s, _, _| {
                        if let Some(v) = &mut s.lightbox {
                            v.key("left");
                        }
                    })
                    .text_lg(),
                )
                .child(format!("{} / {}", view.index + 1, view.assets.len()))
                .child(
                    button("next-output", "›", cx, |s, _, _| {
                        if let Some(v) = &mut s.lightbox {
                            v.key("right");
                        }
                    })
                    .text_lg(),
                )
        }
        if self.output_prompt(&a).is_some() {
            let output = a.clone();
            tools = tools.child(ui::action_button(
                "import-preview",
                "导入到素材库",
                cx,
                move |s, _, _| s.import_output(&output),
            ));
        }
        tools = tools
            .child(ui::action_button(
                "copy-output",
                "复制原图",
                cx,
                move |s, _, _| {
                    let paths = vec![path.clone()];
                    s.background(
                        move || {
                            controls::copy(paths, true, Default::default())
                                .map_err(|e| e.to_string())
                        },
                        |s, _, _| s.toast = Some(("已复制原图".into(), Instant::now())),
                    )
                },
            ))
            .child(ui::action_button(
                "place-output",
                "放到画布",
                cx,
                move |s, _, _| {
                    s.lightbox = None;
                    s.place_results(std::slice::from_ref(&a))
                },
            ))
            .child(
                button("exit-output", "×", cx, |s, _, _| s.lightbox = None)
                    .text_xl()
                    .bg(rgb(0x41414c)),
            );
        let stage = div().absolute().inset_0().child(photo);
        let set_pan = |s: &mut Studio, p| {
            if let Some(v) = &mut s.lightbox {
                v.pan = p
            }
        };
        div()
            .absolute()
            .inset_0()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .occlude()
            .bg(rgba(0x000000dc))
            .on_scroll_wheel(cx.listener(move |s, e: &ScrollWheelEvent, _, cx| {
                cx.stop_propagation();
                if let Some(v) = &mut s.lightbox {
                    let p = viewer::Pane::new((vw, vh), viewer::xy(e.position), false, 1.);
                    v.zoom_at(viewer::wheel(v.zoom, e, 0.5), p);
                    cx.notify()
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(surface.bind(
                div().absolute().inset_0().child(stage.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                        let (u, t) = viewer::xy(e.position);
                        if u < x || u >= x + iw || t < y || t >= y + ih {
                            s.viewer.cancel();
                            s.lightbox = None;
                            cx.stop_propagation();
                        } else if e.click_count == 2
                            && !e.modifiers.alt
                            && let Some(v) = &mut s.lightbox
                        {
                            if v.zoom == 1. && v.pan == (0., 0.) {
                                v.zoom_at(
                                    1. / fit,
                                    viewer::pane(bounds.get(), e.position, false, 1.),
                                );
                            } else {
                                v.zoom = 1.;
                                v.pan = Default::default();
                            }
                        }
                        cx.notify()
                    }),
                )),
                cx,
                set_pan,
            ))
            .child(tools)
    }
}

#[core::prelude::v1::test]
fn generation_intervals() {
    for total in 1..=4 {
        let mut last = 0.;
        for done in 0..total {
            for secs in [0., 1., 7., 25., 1000.] {
                let v = fraction(done, total, secs);
                assert!(v >= last && (0.06..=0.95).contains(&v));
                last = v;
            }
        }
        assert_eq!(fraction(total, total, 0.), 1.);
    }
}

#[core::prelude::v1::test]
fn lightbox_navigation() {
    let a = Arc::new(media::local_record(
        std::path::Path::new("demo.jpg"),
        "demo.jpg".into(),
        "image",
        "jpg".into(),
        0,
    ));
    assert!(Lightbox::open(vec![], 0).is_none());
    let mut view = Lightbox::open(vec![a.clone(), a], 1).unwrap();
    view.zoom_at(20., Default::default());
    assert_eq!(view.zoom, 16.);
    view.zoom_at(0.1, Default::default());
    assert_eq!(view.zoom, 0.5);
    assert!(!view.key("right"));
    assert_eq!(view.index, 0);
    assert_eq!(view.zoom, 1.);
    view.key("left");
    assert_eq!(view.index, 1);
    assert!(view.key("escape"));
}
