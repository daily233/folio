use super::*;
use board::{Region, measure};
use std::{
    io::Read,
    process::{Command as Process, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Instant,
};

#[derive(Clone)]
pub struct Frame {
    time: f64,
    duration: Option<f64>,
    pic: Arc<RenderImage>,
    w: u32,
    h: u32,
}
impl Frame {
    fn rgba(&self) -> Result<image::RgbaImage, String> {
        let mut bytes = self.pic.as_bytes(0).ok_or("没有可用画面")?.to_vec();
        for pixel in bytes.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        image::RgbaImage::from_raw(self.w, self.h, bytes).ok_or_else(|| "画面尺寸错误".into())
    }
}
enum FrameResult {
    Cancelled,
    Copied,
    Saved,
    Cover(std::path::PathBuf, std::path::PathBuf),
}
fn fps(a: &Asset) -> f64 {
    a.fps
        .as_deref()
        .and_then(|x| x.split_whitespace().next()?.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.)
        .unwrap_or(30.)
}
fn stream(a: Arc<Asset>, start: f64, once: bool) -> Receiver<Frame> {
    let (tx, rx) = mpsc::sync_channel(2);
    std::thread::spawn(move || {
        let send = |w, h, raw, time, duration| {
            let Some(buffer) = image::RgbaImage::from_raw(w, h, raw) else {
                return false;
            };
            let pic = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
            tx.send(Frame {
                time,
                pic,
                w,
                h,
                duration,
            })
            .is_ok()
                && !once
        };
        #[cfg(windows)]
        {
            let mut sent = false;
            let result = crate::mf::stream(&a.abs_path, start, |w, h, b, t, duration| {
                sent = true;
                send(w, h, b, t, duration)
            });
            if sent && result.is_ok() {
                return;
            }
        }
        let (w, h) = (
            a.width.unwrap_or(1280).clamp(1, 7680),
            a.height.unwrap_or(720).clamp(1, 4320),
        );
        let rate = fps(&a);
        for bin in [
            "ffmpeg",
            "C:/ffmpeg/bin/ffmpeg.exe",
            "C:/Program Files/ffmpeg/bin/ffmpeg.exe",
            "/usr/local/bin/ffmpeg",
            "/opt/homebrew/bin/ffmpeg",
        ] {
            let mut cmd = Process::new(bin);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            let Ok(mut child) = cmd
                .args([
                    "-nostdin",
                    "-v",
                    "error",
                    "-ss",
                    &start.to_string(),
                    "-i",
                    &a.abs_path,
                    "-an",
                    "-vf",
                    &format!("scale={w}:{h},fps={rate}"),
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "bgra",
                    "pipe:1",
                ])
                .stderr(Stdio::null())
                .stdout(Stdio::piped())
                .spawn()
            else {
                continue;
            };
            let mut pipe = child.stdout.take().unwrap();
            let mut t = start;
            loop {
                let mut bytes = vec![0; (w * h * 4) as usize];
                if pipe.read_exact(&mut bytes).is_err() || !send(w, h, bytes, t, a.duration_sec) {
                    break;
                }
                t += 1. / rate;
            }
            drop(pipe);
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
    });
    rx
}
struct Track {
    a: Arc<Asset>,
    rx: Receiver<Frame>,
    current: Option<Frame>,
    next: Option<Frame>,
    ended: bool,
}
impl Track {
    fn new(a: Arc<Asset>, t: f64) -> Self {
        Self {
            rx: stream(a.clone(), t, false),
            a,
            current: None,
            next: None,
            ended: false,
        }
    }
    fn advance(&mut self, t: f64, cx: &mut App) -> bool {
        let mut changed = false;
        for _ in 0..6 {
            if self.next.is_none() {
                match self.rx.try_recv() {
                    Ok(f) => self.next = Some(f),
                    Err(TryRecvError::Disconnected) => {
                        if !self.ended {
                            self.ended = true;
                            changed = true;
                        }
                        break;
                    }
                    _ => break,
                }
            }
            if self.current.is_some() && self.next.as_ref().unwrap().time > t {
                break;
            }
            if let Some(old) = self.current.take() {
                cx.drop_image(old.pic, None);
            }
            self.current = self.next.take();
            changed = true;
        }
        changed
    }
}
#[derive(Default)]
pub struct Player {
    pub compare: bool,
    ids: Vec<String>,
    tracks: Vec<Track>,
    position: f64,
    duration: f64,
    speed: f64,
    playing: bool,
    repeat: bool,
    zoom: f32,
    last: Option<Instant>,
    region: Region,
    hover: Option<(String, f32, Receiver<Frame>, Option<Frame>)>,
    hover_time: Option<Instant>,
    dragging: bool,
    known_duration: bool,
    last_seek: Option<Instant>,
}
fn shared_duration(times: impl Iterator<Item = f64>) -> Option<f64> {
    times.filter(|v| v.is_finite() && *v > 0.).reduce(f64::min)
}
fn seek_time(f: f32, len: f64) -> f64 {
    (f.clamp(0., 1.) as f64 * len).min((len - 0.04).max(0.))
}
impl Player {
    pub fn frame(&self, id: &str) -> Option<Frame> {
        self.tracks.iter().find(|t| t.a.id == id)?.current.clone()
    }
    pub fn has_video(&self) -> bool {
        !self.tracks.is_empty()
    }
    pub fn toggle(&mut self) {
        if !self.playing && (self.position >= self.duration || self.tracks.iter().all(|t| t.ended))
        {
            self.seek(0.);
        }
        self.playing ^= true;
        self.last = None;
    }
    pub fn clear(&mut self, cx: &mut App) {
        for t in self.tracks.drain(..) {
            if let Some(f) = t.current {
                cx.drop_image(f.pic, None);
            }
        }
        self.dragging = false;
        self.ids.clear();
        self.playing = false;
    }
    fn seek(&mut self, t: f64) {
        self.position = t;
        self.last = None;
        for tr in &mut self.tracks {
            tr.rx = stream(tr.a.clone(), t, false);
            tr.ended = false;
            tr.next = None;
        }
    }
    fn scrub(&mut self, x: Pixels) {
        let b = self.region.get();
        let f = f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.);
        self.last_seek = Some(Instant::now());
        let time = seek_time(f, self.duration);
        if (self.position - time).abs() > 0.01 {
            self.seek(time)
        }
    }
    pub fn drag_seek(&mut self, x: Pixels, finish: bool) {
        if !self.dragging {
            return;
        }
        if finish || self.last_seek.is_none_or(|t| t.elapsed().as_millis() > 100) {
            self.scrub(x)
        }
        if finish {
            self.dragging = false
        }
    }
    pub fn poll(&mut self, cx: &mut App) -> bool {
        let mut changed = false;
        if let Some((_, _, rx, frame)) = &mut self.hover {
            if let Ok(f) = rx.try_recv() {
                *frame = Some(f);
                changed = true
            }
        }
        if self.tracks.is_empty() {
            return changed;
        }
        let now = Instant::now();
        if self.playing && self.tracks.iter().all(|t| t.current.is_some() || t.ended) {
            self.position += self
                .last
                .map_or(0., |i| now.duration_since(i).as_secs_f64())
                * self.speed;
        }
        self.last = Some(now);
        for tr in &mut self.tracks {
            changed |= tr.advance(self.position, cx);
        }
        if let Some(duration) = shared_duration(self.tracks.iter().filter_map(|t| {
            t.current
                .as_ref()
                .and_then(|f| f.duration)
                .or(t.a.duration_sec)
        })) {
            self.known_duration = true;
            self.duration = duration;
        } else {
            self.duration = self.duration.max(self.position);
        }
        if self.playing
            && (self.tracks.iter().all(|t| t.ended)
                || (self.known_duration && self.position >= self.duration))
        {
            if self.repeat && self.tracks.iter().any(|t| t.current.is_some()) {
                self.seek(0.);
            } else {
                self.playing = false;
            }
            changed = true;
        }
        changed
    }
}
impl Studio {
    pub fn hover_video(&mut self, a: Arc<Asset>, cx: &Context<Self>) -> Div {
        let area = Region::default();
        let region = area.clone();
        let mut d = div().relative().size_full().child(measure(area));
        if let Some((id, p, _, Some(f))) = &self.player.hover
            && *id == a.id
        {
            d = d
                .child(
                    img(f.pic.clone())
                        .size_full()
                        .object_fit(ObjectFit::Contain),
                )
                .child(
                    div()
                        .absolute()
                        .bottom_0()
                        .h(px(2.))
                        .w(relative(*p))
                        .bg(rgb(0x38bdf8)),
                );
        } else {
            d = d.child(self.artwork(&a, false));
        }
        d.on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
            let player = &mut s.player;
            if player
                .hover_time
                .is_some_and(|i| i.elapsed().as_millis() < 160)
            {
                return;
            }
            let b = region.get();
            let p = (f32::from(e.position.x - b.origin.x) / f32::from(b.size.width).max(1.))
                .clamp(0., 1.);
            player.hover_time = Some(Instant::now());
            if let Some((_, _, _, Some(f))) = player.hover.take() {
                cx.drop_image(f.pic, None);
            }
            player.hover = Some((
                a.id.clone(),
                p,
                stream(a.clone(), seek_time(p, a.duration_sec.unwrap_or(0.)), true),
                None,
            ));
        }))
    }
    pub fn frame_action(&self, a: &Asset, f: Frame, action: &'static str) {
        let id = a.id.clone();
        let name = format!("{}-{:.3}.png", a.name, f.time);
        let root = self.library.root.clone();
        self.background(
            move || {
                let image = f.rgba()?;
                let path = match action {
                    "拷贝当前画面" => {
                        controls::clipboard(Some(image), &[]).map_err(|e| e.to_string())?;
                        return Ok(FrameResult::Copied);
                    }
                    "保存当前画面" => {
                        let Some(path) = rfd::FileDialog::new()
                            .set_file_name(name)
                            .add_filter("PNG", &["png"])
                            .save_file()
                        else {
                            return Ok(FrameResult::Cancelled);
                        };
                        image
                            .save_with_format(path, image::ImageFormat::Png)
                            .map_err(|e| e.to_string())?;
                        return Ok(FrameResult::Saved);
                    }
                    _ => root
                        .join(".folio/covers")
                        .join(format!("{}.png", uuid::Uuid::new_v4())),
                };
                std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
                image.save(&path).map_err(|e| e.to_string())?;
                Ok(FrameResult::Cover(root, path))
            },
            move |s, result, cx| {
                let now = Instant::now();
                let (root, path) = match result {
                    FrameResult::Cancelled => return,
                    FrameResult::Copied => {
                        s.toast = Some(("已拷贝当前画面", now));
                        return;
                    }
                    FrameResult::Saved => {
                        s.toast = Some(("已保存当前画面", now));
                        return;
                    }
                    FrameResult::Cover(root, path) => (root, path),
                };
                if root != s.library.root {
                    return;
                }
                let Some(asset) = s.library.assets.iter_mut().find(|v| v.id == id) else {
                    return;
                };
                let path = path.to_string_lossy().into_owned();
                if let Some(db) = &s.db {
                    if let Err(e) = db.set_asset_cover(&id, &path) {
                        s.error(e);
                        return;
                    }
                    Arc::make_mut(asset).cover_path = Some(path);
                    s.decoder.invalidate(&id, cx);
                    s.toast = Some(("视频封面已更新", now));
                }
            },
        );
    }
    pub fn cinema(&mut self, items: Vec<Arc<Asset>>, cx: &mut Context<Self>) -> Div {
        let ids: Vec<_> = items.iter().map(|a| a.id.clone()).collect();
        if ids != self.player.ids {
            let compare = self.player.compare;
            self.player.clear(cx);
            if let Some((_, _, _, Some(f))) = self.player.hover.take() {
                cx.drop_image(f.pic, None);
            }
            let tracks: Vec<_> = items
                .iter()
                .filter(|a| a.file_type == "video")
                .map(|a| Track::new(a.clone(), 0.))
                .collect();
            let duration = shared_duration(tracks.iter().filter_map(|t| t.a.duration_sec));
            self.player = Player {
                compare,
                ids,
                tracks,
                known_duration: duration.is_some(),
                duration: duration.unwrap_or(1.),
                zoom: 1.,
                speed: 1.,
                playing: true,
                ..Default::default()
            };
        }
        let mut views = bar().flex_1().min_h_0().overflow_hidden();
        for (n, a) in items.iter().enumerate() {
            let mut view = stack().flex_1().min_w_0().h_full().overflow_hidden();
            let context = a.clone();
            let mut surface = div()
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        s.selection.current = Some(context.id.clone());
                        s.menu(
                            "预览素材",
                            Some(context.clone()),
                            String::new(),
                            e.position,
                            w,
                            cx,
                        )
                    }),
                )
                .flex()
                .items_center()
                .justify_center()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .bg(rgb(0x101014));
            let mut visual = div().flex_shrink_0().size(relative(self.player.zoom));
            if let Some(t) = self.player.tracks.iter().find(|t| t.a.id == a.id) {
                if let Some(f) = &t.current {
                    visual = visual.child(
                        img(f.pic.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    );
                } else {
                    if t.ended {
                        view = view.child(ui::fallback(a, n, cx));
                    }
                    visual = visual.child(self.artwork(a, true));
                }
            } else {
                visual = visual.child(self.artwork(a, true));
            }
            surface = surface.child(visual);
            views = views.child(view.child(surface).child(div().truncate().child(format!(
                "{}   {}",
                a.name,
                ui::spec(a)
            ))));
        }
        let p = &self.player;
        let mut tools =
            bar()
                .bg(rgb(0x202026))
                .flex_wrap()
                .child(button("exit", "返回", cx, |s, _, _| s.leave()));
        if p.has_video() {
            tools = tools
                .child(button(
                    "play",
                    if p.playing { "暂停" } else { "播放" },
                    cx,
                    |s, _, _| s.player.toggle(),
                ))
                .child(format!("{:.1} / {:.1}s", p.position, p.duration))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w(px(90.))
                        .h(px(14.))
                        .bg(rgb(0x383840))
                        .child(measure(p.region.clone()))
                        .child(
                            div()
                                .h_full()
                                .w(relative((p.position / p.duration).clamp(0., 1.) as f32))
                                .bg(rgb(0x38bdf8)),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|s, e: &MouseDownEvent, _, cx| {
                                s.player.dragging = true;
                                s.player.scrub(e.position.x);
                                cx.notify();
                            }),
                        ),
                );
            for (i, v) in [0.5, 1., 1.5, 2.].into_iter().enumerate() {
                tools = tools.child(
                    button(("rate", i), format!("{v}x"), cx, move |s, _, _| {
                        s.player.speed = v
                    })
                    .when(p.speed == v, |d| d.text_color(rgb(0x38bdf8))),
                );
            }
            tools = tools.child(
                button("loop", "循环", cx, |s, _, _| s.player.repeat ^= true)
                    .when(p.repeat, |d| d.text_color(rgb(0x38bdf8))),
            );
        }
        stack()
            .flex_1()
            .min_w_0()
            .child(
                views.on_scroll_wheel(cx.listener(|s, e: &ScrollWheelEvent, _, cx| {
                    s.player.zoom = (s.player.zoom
                        * (f32::from(e.delta.pixel_delta(px(20.)).y) * 0.003).exp())
                    .clamp(0.2, 5.);
                    cx.notify();
                })),
            )
            .child(tools)
    }
}
#[core::prelude::v1::test]
fn synchronized_seek() {
    assert_eq!(shared_duration([30., 12.].into_iter()), Some(12.));
    assert_eq!(shared_duration([f64::NAN, 0.].into_iter()), None);
    assert_eq!(seek_time(0.5, 12.), 6.);
    assert_eq!(seek_time(-1., 12.), 0.);
    assert!(seek_time(2., 12.) < 12.);
}

#[core::prelude::v1::test]
fn captured_bgra_frame_preserves_alpha_and_channels() {
    let pixels = image::RgbaImage::from_pixel(2, 1, image::Rgba([13, 24, 178, 207]));
    let frame = Frame {
        w: 2,
        h: 1,
        time: 0.,
        duration: None,
        pic: Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),
    };
    assert_eq!(frame.rgba().unwrap().get_pixel(1, 0).0, [178, 24, 13, 207]);
    assert_eq!(frame.pic.as_bytes(0).unwrap()[0], 13);
}
