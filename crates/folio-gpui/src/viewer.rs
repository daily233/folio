use super::*;
pub use crate::viewer_math::*;
use std::time::Instant;

pub fn xy(p: Point<Pixels>) -> Pair {
    (p.x.into(), p.y.into())
}
pub fn pane(b: Bounds<Pixels>, pos: Point<Pixels>, side: bool, split: f32) -> Pane {
    Pane::new(
        (b.size.width.into(), b.size.height.into()),
        xy(pos - b.origin),
        side,
        split,
    )
}
pub fn tier(size: Pair, zoom: f32, scale: f32) -> media::Tier {
    let side = size.0.max(size.1);
    if side <= 0. {
        media::Tier::High
    } else {
        media::Tier::screen((side * zoom * scale) as f64)
    }
}
pub fn wheel(z: f32, e: &ScrollWheelEvent, min: f32) -> f32 {
    (z * (f32::from(e.delta.pixel_delta(px(20.)).y) * 0.003).exp()).clamp(min, MAX)
}

#[derive(Clone)]
pub enum Source {
    File(Arc<Asset>, media::Effects),
    Online(Arc<RenderImage>),
}
struct Sample {
    pos: Point<Pixels>,
    pane: Pane,
    pan: Pair,
    zoom: f32,
}
#[derive(Default)]
pub struct Viewer {
    owner: Option<board::Region>,
    middle: Option<(Point<Pixels>, Pair)>,
    tile: Option<(String, (u32, u32), Arc<RenderImage>)>,
    // Retain both sides while crossing a comparison divider, including in-flight decodes.
    cache: HashMap<String, Option<Arc<image::RgbaImage>>>,
    idle: Option<Instant>,
    sample: Option<Sample>,
    pending: bool,
    key: String,
    pixels: Option<Arc<image::RgbaImage>>,
    message: Option<(String, Instant)>,
}
impl Viewer {
    pub fn tick(&mut self) -> bool {
        if self.sample.is_none()
            && self
                .idle
                .is_some_and(|t| t.elapsed() >= Duration::from_secs(30))
        {
            self.idle = None;
            self.cache.clear();
            self.key.clear();
            self.pixels = None;
        }
        if self
            .message
            .as_ref()
            .is_some_and(|(_, t)| t.elapsed() >= Duration::from_millis(1600))
        {
            self.message = None;
            true
        } else {
            false
        }
    }
    pub fn cancel(&mut self) {
        self.owner = None;
        self.middle = None;
        self.sample = None;
        self.pending = false;
    }
    fn update(&mut self, source: &Source, sample: Sample, done: &Sender<Completion>) {
        self.idle = Some(Instant::now());
        self.sample = Some(sample);
        let key = match source {
            Source::File(a, fx) => format!("{}:{}:{fx:?}", a.abs_path, a.modified_at),
            Source::Online(pic) => format!("online:{}", pic.id.0),
        };
        if key == self.key {
            return;
        }
        let previous = std::mem::replace(&mut self.key, key.clone());
        if let Some(pixels) = self.cache.get(&key) {
            self.pixels = pixels.clone();
            return;
        }
        if self.cache.len() >= 2 {
            self.cache.retain(|k, _| k == &previous)
        }
        self.cache.insert(key.clone(), None);
        self.pixels = None;
        let source = source.clone();
        let tx = done.clone();
        std::thread::spawn(move || {
            let pixels = match source {
                Source::File(a, fx) => fx.original(&a.abs_path).ok(),
                Source::Online(pic) => {
                    let size = pic.size(0);
                    pic.as_bytes(0).and_then(|b| {
                        video::from_bgra(
                            i32::from(size.width) as u32,
                            i32::from(size.height) as u32,
                            b.to_vec(),
                        )
                    })
                }
            }
            .map(Arc::new);
            let _ = tx.send(Box::new(move |s, cx| {
                let v = &mut s.viewer;
                if !v.cache.contains_key(&key) {
                    return;
                }
                if pixels.is_some() {
                    v.cache.insert(key.clone(), pixels.clone());
                } else {
                    v.cache.remove(&key);
                }
                if v.key == key {
                    v.pixels = pixels;
                    if v.pixels.is_none() {
                        v.cancel();
                        v.key.clear();
                        v.message = Some(("无法读取原图".into(), Instant::now()));
                    } else if v.pending {
                        v.copy(cx)
                    }
                    cx.notify()
                }
            }));
        });
    }
    fn pixel(&self) -> Option<(u32, u32)> {
        let s = self.sample.as_ref()?;
        s.pane
            .pixel(s.pan, s.zoom, self.pixels.as_ref()?.dimensions())
    }
    fn color(&self) -> Option<String> {
        Some(hex(self.pixels.as_ref()?[self.pixel()?].0))
    }
    fn copy(&mut self, cx: &mut App) {
        if self.pixels.is_none() {
            self.pending = true;
            return;
        }
        if let Some(hex) = self.color() {
            cx.write_to_clipboard(ClipboardItem::new_string(hex.clone()));
            self.message = Some((format!("已吸取颜色 {hex}"), Instant::now()));
        }
        self.cancel()
    }
    pub fn overlay(&mut self, w: &mut Window) -> Option<Div> {
        let target = self.pixel();
        if self
            .tile
            .as_ref()
            .is_some_and(|(key, pos, _)| key != &self.key || Some(*pos) != target)
            && let Some((_, _, old)) = self.tile.take()
        {
            let _ = w.drop_image(old);
        }
        if let Some((msg, t)) = &self.message
            && t.elapsed() < Duration::from_millis(1600)
            && (self.sample.is_none() || self.pending)
        {
            return Some(
                bar()
                    .absolute()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .bottom_8()
                    .left(relative(0.4))
                    .rounded_full()
                    .bg(rgb(0x222631))
                    .px_3()
                    .py_1()
                    .child(msg.clone()),
            );
        }
        if self.pending {
            return None;
        }
        let s = self.sample.as_ref()?;
        let (x, y) = target?;
        let pic = if let Some((_, _, pic)) = &self.tile {
            pic.clone()
        } else {
            let pixels = self.pixels.as_ref()?;
            // Odd size keeps the centre texel directly beneath the reticle.
            let crop = image::RgbaImage::from_fn(149, 149, |i, j| {
                let (u, v) = (
                    (x as i64 + lens_offset(i)) as u32,
                    (y as i64 + lens_offset(j)) as u32,
                );
                pixels
                    .get_pixel_checked(u, v)
                    .copied()
                    .unwrap_or(image::Rgba([20, 22, 28, 255]))
            });
            let media::Media::Picture(pic) = media::picture(crop) else {
                return None;
            };
            self.tile = Some((self.key.clone(), (x, y), pic.clone()));
            pic
        };
        let size = w.viewport_size();
        let (l, t) = placement(xy(s.pos), (size.width.into(), size.height.into()));
        let alt = w.modifiers().alt;
        let mut lens = div()
            .relative()
            .size(px(149.))
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .rounded_xl()
            .bg(rgb(0x14161c))
            .child(img(pic).size_full())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded_xl()
                    .border_1()
                    .border_color(rgba(0xffffff88)),
            );
        for (a, b) in [(61., 74.), (78., 74.), (74., 61.), (74., 78.)] {
            let (dx, dy) = if b == 74. { (10., 1.) } else { (1., 10.) };
            for pad in [1., 0.] {
                lens = lens.child(
                    div()
                        .absolute()
                        .left(px(a - pad))
                        .top(px(b - pad))
                        .w(px(dx + 2. * pad))
                        .h(px(dy + 2. * pad))
                        .bg(rgb(if pad > 0. {
                            0x101010
                        } else if alt {
                            0x38bdf8
                        } else {
                            0xffffff
                        })),
                );
            }
        }
        let mut d = stack()
            .absolute()
            .left(px(l))
            .top(px(t))
            .min_w_0()
            .overflow_hidden()
            .items_center()
            .gap_1()
            .shadow_lg()
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(lens);
        if alt {
            let hex = self.color()?;
            d = d.child(
                bar()
                    .rounded_full()
                    .px_3()
                    .h(px(26.))
                    .bg(rgb(0x15171e))
                    .text_sm()
                    .text_color(rgb(0xffffff))
                    .child(
                        div()
                            .size(px(14.))
                            .rounded_full()
                            .bg(rgb(u32::from_str_radix(&hex[1..], 16).ok()?)),
                    )
                    .child(hex),
            );
        }
        Some(d)
    }
}

// One measured surface owns the whole gesture, including both comparison panes.
pub struct Surface {
    pub region: board::Region,
    pub fit_size: Option<Pair>,
    pub side: bool,
    pub split: f32,
    pub sources: Vec<Option<Source>>,
    pub zoom: f32,
    pub pan: Pair,
}
impl Surface {
    fn owns(&self, s: &Studio) -> bool {
        s.viewer
            .owner
            .as_ref()
            .is_some_and(|owner| std::rc::Rc::ptr_eq(owner, &self.region))
    }
    fn at(&self, p: Point<Pixels>) -> Pane {
        pane(self.region.get(), p, self.side, self.split)
    }
    fn inspect(&self, s: &mut Studio, pos: Point<Pixels>) {
        let mut pane = self.at(pos);
        if let Some(size) = self.fit_size {
            pane.size = size
        }
        if let Some(Some(source)) = self.sources.get(pane.right as usize) {
            s.viewer.update(
                source,
                Sample {
                    pos,
                    pane,
                    pan: self.pan,
                    zoom: self.zoom,
                },
                &s.done,
            )
        } else {
            s.viewer.cancel()
        }
    }
    pub fn bind(
        self,
        d: Div,
        cx: &Context<Studio>,
        set: impl Fn(&mut Studio, Pair) + 'static,
    ) -> Div {
        let v = std::rc::Rc::new(self);
        let down = v.clone();
        let release = v.clone();
        let outside = v.clone();
        let middle = v.clone();
        let middle_out = v.clone();
        d.min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(board::measure(v.region.clone()))
            .on_mouse_down(
                MouseButton::Middle,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    s.viewer.cancel();
                    if down.zoom > 1. {
                        s.viewer.owner = Some(down.region.clone());
                        s.viewer.middle = Some((e.position, down.pan))
                    }
                    cx.notify()
                }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener({
                    let v = v.clone();
                    move |s, e: &MouseDownEvent, _, cx| {
                        if e.click_count == 1 || e.modifiers.alt {
                            s.viewer.cancel();
                            s.viewer.owner = Some(v.region.clone());
                            v.inspect(s, e.position);
                            if s.viewer.sample.is_some() {
                                cx.stop_propagation();
                                cx.notify()
                            }
                        }
                    }
                }),
            )
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                if !v.owns(s) {
                    return;
                }
                if let Some((start, pan)) = s.viewer.middle {
                    if e.pressed_button == Some(MouseButton::Middle) {
                        // Multiple motion events can arrive before the next render.
                        let delta = xy(e.position - start);
                        set(
                            s,
                            zoom_around(
                                (pan.0 + delta.0, pan.1 + delta.1),
                                v.zoom,
                                v.zoom,
                                (0., 0.),
                                v.at(e.position).size,
                            ),
                        );
                    } else {
                        s.viewer.middle = None
                    }
                } else if s.viewer.sample.is_some() && !s.viewer.pending {
                    if e.pressed_button == Some(MouseButton::Left) {
                        v.inspect(s, e.position)
                    } else {
                        s.viewer.cancel()
                    }
                } else {
                    return;
                }
                cx.stop_propagation();
                cx.notify()
            }))
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(move |s, _, _, _| {
                    if middle.owns(s) {
                        s.viewer.middle = None
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Middle,
                cx.listener(move |s, _, _, _| {
                    if middle_out.owns(s) {
                        s.viewer.middle = None
                    }
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(move |s, _, _, cx| {
                    if outside.owns(s) && !s.viewer.pending {
                        s.viewer.cancel();
                        cx.notify()
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseUpEvent, _, cx| {
                    if release.owns(s) && s.viewer.sample.is_some() && !s.viewer.pending {
                        if e.modifiers.alt {
                            release.inspect(s, e.position);
                            if s.viewer.sample.is_some() {
                                s.viewer.copy(cx)
                            }
                        } else {
                            s.viewer.cancel()
                        }
                        cx.stop_propagation();
                        cx.notify()
                    }
                }),
            )
    }
}
