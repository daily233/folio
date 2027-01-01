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
