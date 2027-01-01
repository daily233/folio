use super::*;
pub(crate) mod codecs;
mod probe;
use board::{Region, measure};
pub(crate) use folio_core::video_tools::{command, find_ffmpeg, find_ffprobe};
pub(crate) use probe::{Info, probe, purge_probe};
use std::{
    io::Read,
    process::Stdio,
    sync::atomic::{AtomicBool, Ordering},
    sync::mpsc::{self, Receiver, TryRecvError},
    time::Instant,
};

// Only URLs registered by a live Explore preview may use network protocols.
static STREAMS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
    std::sync::LazyLock::new(Default::default);
pub(crate) struct StreamUrl(pub String);
impl StreamUrl {
    pub fn register(url: String) -> Self {
        STREAMS.lock().unwrap().insert(url.clone());
        Self(url)
    }
}
impl Drop for StreamUrl {
    fn drop(&mut self) {
        STREAMS.lock().unwrap().remove(&self.0);
    }
}
fn streaming(path: &str) -> bool {
    path.starts_with("http://127.0.0.1:") && STREAMS.lock().unwrap().contains(path)
}
pub(crate) fn input_options(cmd: &mut std::process::Command, path: &str) {
    if streaming(path) {
        let format = if path.ends_with(".webm") {
            "matroska"
        } else {
            "mov"
        };
        cmd.env("no_proxy", "127.0.0.1")
            .args(["-protocol_whitelist", "http,tcp", "-f", format]);
    } else {
        cmd.args(["-protocol_whitelist", "file"]);
    }
}
#[derive(Clone)]
pub struct Frame {
    pub(crate) time: f64,
    duration: Option<f64>,
    rate: f64,
    scaled: bool,
    pic: Arc<RenderImage>,
    pub(crate) w: u32,
    pub(crate) h: u32,
}
impl Frame {
    pub(crate) fn index(&self) -> i64 {
        (self.time * self.rate).round() as i64
    }
    pub(crate) fn rate(&self) -> f64 {
        self.rate
    }
    #[cfg(test)]
    pub(crate) fn test_frame(time: f64) -> Self {
        Self {
            time,
            duration: None,
            rate: 30.,
            scaled: false,
            pic: Arc::new(RenderImage::new(vec![image::Frame::new(
                image::RgbaImage::new(1, 1),
            )])),
            w: 1,
            h: 1,
        }
    }
    pub(crate) fn native(&self, a: Arc<Asset>) -> Result<Self, String> {
        if !self.scaled {
            return Ok(self.clone());
        }
        stream(a, self.time, true)
            .recv_timeout(Duration::from_secs(30))
            .map_err(|_| "原分辨率截帧失败".to_owned())
    }
    pub(crate) fn rgba(&self) -> Result<image::RgbaImage, String> {
        let bytes = self.pic.as_bytes(0).ok_or("没有可用画面")?.to_vec();
        from_bgra(self.w, self.h, bytes).ok_or_else(|| "画面尺寸错误".into())
    }
}

pub(crate) fn from_bgra(w: u32, h: u32, mut bytes: Vec<u8>) -> Option<image::RgbaImage> {
    for pixel in bytes.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    image::RgbaImage::from_raw(w, h, bytes)
}

enum FrameResult {
    Cancelled,
    Copied,
    Saved,
    Cover(std::path::PathBuf, std::path::PathBuf),
}
pub fn poster(a: Arc<Asset>) -> Option<image::DynamicImage> {
    stream(a, 0., true)
        .recv_timeout(Duration::from_secs(12))
        .ok()?
        .rgba()
        .ok()
        .map(image::DynamicImage::ImageRgba8)
}

pub(crate) struct VideoSamples {
    pub duration: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub frames: Vec<(f64, Vec<u8>)>,
    pub fallback_cover: bool,
}

pub(crate) fn sample_timestamps(duration: Option<f64>, limit: usize) -> Vec<f64> {
    if limit == 0 {
        return vec![];
    }
    let Some(d) = duration.filter(|d| d.is_finite() && *d >= 0.) else {
        return [0., 2., 5.].into_iter().take(limit).collect();
    };
    if d < 0.5 {
        return vec![0.];
    }
    let n = limit.min(if d <= 10. {
        6
    } else if d <= 60. {
        8
    } else {
        10
    });
    if n == 1 {
        return vec![d * 0.5];
    }
    (0..n)
        .map(|i| d * (0.05 + 0.9 * i as f64 / (n - 1) as f64))
        .collect()
}

pub(crate) fn format_ts(sec: f64) -> String {
    let t = sec.round() as u64;
    if t >= 3600 {
        format!("{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{:02}:{:02}", t / 60, t % 60)
    }
}

fn sample_png(pic: image::DynamicImage, side: u32) -> Option<Vec<u8>> {
    let pic = if pic.width().max(pic.height()) > side {
        pic.resize(side, side, image::imageops::FilterType::Triangle)
    } else {
        pic
    };
    let mut out = std::io::Cursor::new(Vec::new());
    pic.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

fn ffmpeg_sample(
    bin: &std::path::Path,
    path: &str,
    t: f64,
    side: u32,
    stop: &AtomicBool,
) -> Option<Vec<u8>> {
    let mut cmd = command(bin);
    input_options(&mut cmd, path);
    let scale =
        format!("scale='min(iw,{side})':'min(ih,{side})':force_original_aspect_ratio=decrease");
    let mut child = cmd
        .args([
            "-nostdin",
            "-v",
            "error",
            "-ss",
            &format!("{t:.6}"),
            "-i",
            path,
            "-frames:v",
            "1",
            "-vf",
            &scale,
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut pipe = child.stdout.take()?;
    // Drain stdout concurrently so large PNGs cannot block the child while we poll cancellation.
    std::thread::scope(|scope| {
        let reader = scope.spawn(move || {
            let mut bytes = Vec::new();
            pipe.read_to_end(&mut bytes).map(|_| bytes)
        });
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => break,
                Ok(Some(_)) => return None,
                Ok(None)
                    if !stop.load(Ordering::Acquire)
                        && start.elapsed() < Duration::from_secs(15) =>
                {
                    std::thread::sleep(Duration::from_millis(15))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        }
        let bytes = reader.join().ok()?.ok()?;
        bytes.starts_with(b"\x89PNG\r\n\x1a\n").then_some(bytes)
    })
}

#[cfg(windows)]
fn native_sample(path: &str, t: f64, side: u32, stop: &AtomicBool) -> Option<Vec<u8>> {
    let mut png = None;
    if !stop.load(Ordering::Acquire) {
        let _ = crate::mf::stream(path, t, |w, h, bytes, _, _| {
            if !stop.load(Ordering::Acquire)
                && let Some(pic) = from_bgra(w, h, bytes)
            {
                png = sample_png(image::DynamicImage::ImageRgba8(pic), side);
            }
            false
        });
    }
    png
}

pub(crate) fn sample_frames_png(
    a: &Asset,
    max_frames: usize,
    max_side: u32,
    stop: &AtomicBool,
) -> Result<VideoSamples, String> {
    let check = || {
        if stop.load(Ordering::Acquire) {
            Err("已取消")
        } else {
            Ok(())
        }
    };
    check()?;
    if max_frames == 0 || max_side == 0 {
        return Err("视频抽帧参数无效".into());
    }
    // Agent attachments are local files. Never pass arbitrary URLs to Media Foundation.
    let local = std::path::Path::new(&a.abs_path).is_file();
    let info = if local { probe(&a.abs_path) } else { None };
    let dims = info.as_ref().map(|i| i.dimensions(false));
    let duration = info
        .as_ref()
        .and_then(|i| i.duration)
        .or(a.duration_sec)
        .filter(|d| d.is_finite() && *d > 0.);
    let fps = info
        .as_ref()
        .and_then(Info::fps)
        .or_else(|| probe::parse_rate(a.fps.as_deref()?.split_whitespace().next()?));
    let bin = find_ffmpeg();
    let mut frames = vec![];
    for t in sample_timestamps(duration, if local { max_frames } else { 0 }) {
        check()?;
        let png = bin
            .as_ref()
            .and_then(|bin| ffmpeg_sample(bin, &a.abs_path, t, max_side, stop));
        #[cfg(windows)]
        let png = png.or_else(|| native_sample(&a.abs_path, t, max_side, stop));
        if let Some(bytes) = png {
            frames.push((t, bytes));
        }
    }
    check()?;
    let fallback_cover = frames.is_empty();
    if fallback_cover {
        let cover = a
            .cover_path
            .as_ref()
            .and_then(|path| {
                let mut reader = image::ImageReader::open(path)
                    .ok()?
                    .with_guessed_format()
                    .ok()?;
                let mut limits = image::Limits::default();
                limits.max_alloc = Some(256 << 20);
                reader.limits(limits);
                sample_png(reader.decode().ok()?, max_side)
            })
            .ok_or("无法提取该视频画面，请确认文件未损坏或已安装 FFmpeg")?;
        frames.push((0., cover));
    }
    check()?;
    Ok(VideoSamples {
        duration,
        width: dims.map(|d| d.0).or(a.width),
        height: dims.map(|d| d.1).or(a.height),
        fps,
        frames,
        fallback_cover,
    })
}

pub(crate) fn fps(a: &Asset) -> f64 {
    a.fps
        .as_deref()
        .and_then(|x| probe::parse_rate(x.split_whitespace().next()?))
        .filter(|v| v.is_finite() && *v > 0.)
        .unwrap_or(30.)
}
fn stream(a: Arc<Asset>, start: f64, once: bool) -> Receiver<Frame> {
    decode(a, start, once, None)
}
fn decode(a: Arc<Asset>, start: f64, once: bool, hover: Option<f32>) -> Receiver<Frame> {
    let (tx, rx) = mpsc::sync_channel(2);
    std::thread::spawn(move || {
        let info = probe(&a.abs_path);
        let duration = info.as_ref().and_then(|v| v.duration).or(a.duration_sec);
        let rate = info.as_ref().and_then(Info::fps).unwrap_or_else(|| fps(&a));
        let start = hover.map_or(start, |fraction| {
            seek_time(fraction, duration.unwrap_or(0.))
        });
        let send = |w, h, raw, time, duration, scaled| {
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
                rate,
                scaled,
            })
            .is_ok()
                && !once
        };
        let ffmpeg = find_ffmpeg();
        // RGB32 discards the alpha plane. Prefer FFmpeg for identified alpha streams.
        #[cfg(windows)]
        if ffmpeg.is_none()
            || !info
                .as_ref()
                .is_some_and(|v| v.alpha || v.rotated || v.width.max(v.height) > 1920)
        {
            let mut sent = false;
            let result = crate::mf::stream(&a.abs_path, start, |w, h, b, t, len| {
                sent = true;
                send(w, h, b, t, duration.or(len), false)
            });
            if sent && result.is_ok() {
                return;
            }
        }
        let Some(bin) = ffmpeg else {
            codecs::missing();
            return;
        };
        let Some(info) = info.or_else(|| {
            let data =
                folio_core::video_meta::inspect(std::path::Path::new(&a.abs_path), &a.format);
            Some(Info {
                width: data.width.or(a.width)?,
                height: data.height.or(a.height)?,
                rate: None,
                duration: data.duration.or(duration),
                rotated: false,
                alpha: false,
            })
        }) else {
            return;
        };
        let (w, h) = info.dimensions(!once || hover.is_some());
        if !(1..=40_000_000).contains(&(u64::from(w) * u64::from(h))) {
            return;
        }
        let scaled = (w, h) != info.dimensions(false);
        let mut cmd = command(&bin);
        input_options(&mut cmd, &a.abs_path);
        cmd.args([
            "-nostdin",
            "-v",
            "error",
            "-ss",
            &start.to_string(),
            "-i",
            &a.abs_path,
            "-map",
            "0:v:0",
            "-an",
        ]);
        if once {
            cmd.args(["-frames:v", "1"]);
        }
        let mut filters = Vec::new();
        // Pin rawvideo row length even when dimensions came from metadata.
        {
            let scaler = if info.alpha {
                "bilinear"
            } else {
                "fast_bilinear"
            };
            filters.push(format!("scale={w}:{h}:flags={scaler}"));
        }
        if !once {
            filters.push(format!("fps={rate}"));
        }
        if !filters.is_empty() {
            cmd.args(["-vf", &filters.join(",")]);
        }
        let Ok(mut child) = cmd
            .args(["-f", "rawvideo", "-pix_fmt", "bgra", "pipe:1"])
            .stderr(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
        else {
            return;
        };
        let mut pipe = child.stdout.take().unwrap();
        let mut t = start;
        loop {
            let mut bytes = vec![0; (w * h * 4) as usize];
            if pipe.read_exact(&mut bytes).is_err()
                || !send(w, h, bytes, t, info.duration.or(duration), scaled)
            {
                break;
            }
            t += 1. / rate;
        }
        drop(pipe);
        let _ = child.kill();
        let _ = child.wait();
    });
    rx
}
pub struct Reference {
    pub paused: bool,
    pending_steps: u8,
    pending_seek: Option<f32>,
    offset: f64,
    pub item: String,
    track: Track,
    start: Option<Instant>,
}
fn clamp_seek(t: f64, duration: f64) -> f64 {
    if t.is_finite() {
        t.clamp(0., duration)
    } else {
        0.
    }
}
#[cfg(test)]
#[core::prelude::v1::test]
fn board_seek_bounds() {
    assert_eq!(clamp_seek(-1., 12.), 0.);
    assert_eq!(clamp_seek(4.5, 12.), 4.5);
    assert_eq!(clamp_seek(23., 12.), 12.);
    assert_eq!(clamp_seek(f64::NAN, 12.), 0.);
}
impl Reference {
    pub fn matches(&self, p: &depth::Purge) -> bool {
        p.matches(&self.track.a)
    }
    pub fn new(item: String, a: Arc<Asset>) -> Self {
        Self {
            paused: false,
            pending_steps: 0,
            pending_seek: None,
            offset: 0.,
            item,
            track: Track::new(a, 0.),
            start: None,
        }
    }
    pub fn duration(&self) -> f64 {
        self.track
            .current
            .as_ref()
            .and_then(|f| f.duration)
            .or(self.track.a.duration_sec)
            .filter(|v| v.is_finite() && *v > 0.)
            .unwrap_or(0.)
    }
    pub fn rate(&self) -> f64 {
        self.track
            .current
            .as_ref()
            .map_or_else(|| fps(&self.track.a), Frame::rate)
    }
    pub fn position(&self) -> f64 {
        if !self.track.fresh {
            return self.offset;
        }
        self.track.current.as_ref().map_or(self.offset, |f| f.time)
    }
    pub fn seek_fraction(&mut self, f: f32) {
        if self.duration() > 0. {
            self.seek(f as f64 * self.duration());
        } else {
            self.pending_seek = Some(f);
        }
    }
    pub fn seek(&mut self, t: f64) {
        let duration = self.duration();
        self.offset = clamp_seek(t, duration);
        self.pending_steps = 0;
        self.pending_seek = None;
        self.start = None;
        let target = self.offset.min((duration - 1. / self.rate()).max(0.));
        // Keep the displayed texture until the new decoder yields a frame.
        self.track.rx = stream(self.track.a.clone(), target, false);
        self.track.next = None;
        self.track.ended = false;
        self.track.fresh = false;
    }
    pub fn frame(&self) -> Option<Frame> {
        self.track.current.clone()
    }
    pub fn resume(&mut self) {
        self.paused = false;
        self.pending_steps = 0;
        self.start = None;
    }
    pub fn step(&mut self, delta: i32) {
        self.paused = true;
        self.start = None;
        self.offset = self.position();
        if delta > 0 {
            // Consume exactly one presentation sample even on variable-rate streams.
            self.pending_steps = self.pending_steps.saturating_add(1);
        } else {
            self.pending_steps = 0;
            if delta < 0 {
                self.seek(self.offset - 1. / self.rate());
            }
        }
    }
    pub fn pic(&self) -> Option<Arc<RenderImage>> {
        Some(self.track.current.as_ref()?.pic.clone())
    }
    pub fn poll(&mut self, cx: &mut App) -> bool {
        if self.duration() > 0.
            && let Some(f) = self.pending_seek.take()
        {
            self.seek_fraction(f);
        }
        if self.paused {
            if !self.track.fresh {
                return self.track.advance(self.offset, cx);
            }
            if self.pending_steps == 0 {
                return false;
            }
            if let Some(next) = self
                .track
                .next
                .take()
                .or_else(|| self.track.rx.try_recv().ok())
            {
                self.pending_steps -= 1;
                self.offset = next.time;
                if let Some(old) = self.track.current.replace(next) {
                    cx.drop_image(old.pic, None);
                }
                return true;
            }
            return false;
        }
        let t = self.offset + self.start.map_or(0., |i| i.elapsed().as_secs_f64());
        let changed = self.track.advance(t, cx);
        if self.track.fresh {
            self.start.get_or_insert_with(Instant::now);
            if self.track.ended {
                self.seek(0.);
            }
        }
        changed
    }
}
struct Track {
    audio_path: String,
    a: Arc<Asset>,
    rx: Receiver<Frame>,
    current: Option<Frame>,
    next: Option<Frame>,
    audio: Option<audio::Audio>,
    fresh: bool,
    ended: bool,
}
impl Track {
    fn new(a: Arc<Asset>, t: f64) -> Self {
        let audio_only = a.file_type == "audio";
        Self {
            audio_path: a.abs_path.clone(),
            rx: if audio_only {
                mpsc::channel().1
            } else {
                stream(a.clone(), t, false)
            },
            a,
            current: None,
            next: None,
            audio: None,
            fresh: audio_only,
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
            if self.fresh && self.next.as_ref().unwrap().time > t {
                break;
            }
            if let Some(old) = self.current.take() {
                cx.drop_image(old.pic, None);
            }
            self.fresh = true;
            self.current = self.next.take();
            changed = true;
        }
        changed
    }
}
#[derive(Default)]
pub struct Player {
    pub compare: bool,
    pub first: Option<String>,
    split: bool,
    swapped: bool,
    ratio: f32,
    divider: bool,
    stage: Region,
    volume_region: Region,
    volume_drag: bool,
    volume: f32,
    muted: [bool; 2],
    pan: (f32, f32),
    press: Option<(Point<Pixels>, f64)>,
    scrubbing: bool,
    hint: Option<f32>,
    ids: Vec<String>,
    tracks: Vec<Track>,
    position: f64,
    duration: f64,
    speed: f64,
    playing: bool,
    repeat: bool,
    zoom: f32,
    zoom_start: Option<(Instant, Point<Pixels>)>,
    last: Option<Instant>,
    region: Region,
    hover: Option<(String, f32, Receiver<Frame>, Option<Frame>)>,
    hover_time: Option<Instant>,
    dragging: bool,
    known_duration: bool,
    audio_failed: bool,
    resume_seek: bool,
    last_seek: Option<Instant>,
}
fn shared_duration(times: impl Iterator<Item = f64>) -> Option<f64> {
    times.filter(|v| v.is_finite() && *v > 0.).reduce(f64::min)
}
fn seek_time(f: f32, len: f64) -> f64 {
    (f.clamp(0., 1.) as f64 * len).min((len - 0.04).max(0.))
}
pub(crate) fn clock(t: f64) -> String {
    let t = t.max(0.) as u64;
    format!("{:02}:{:02}", t / 60, t % 60)
}
fn fraction(region: &Region, x: Pixels) -> f32 {
    let b = region.get();
    (f32::from(x - b.origin.x) / f32::from(b.size.width).max(1.)).clamp(0., 1.)
}
impl Player {
    pub(crate) fn cancel_gesture(&mut self) {
        self.zoom_start = None;
        self.press = None;
        self.divider = false;
        self.scrubbing = false;
    }
    fn pane(&self, pos: Point<Pixels>) -> viewer::Pane {
        viewer::pane(
            self.stage.get(),
            pos,
            self.compare && !self.split,
            self.ratio,
        )
    }
    fn zoom_at(&mut self, k: f32, pos: Point<Pixels>) {
        let pane = self.pane(pos);
        self.scale(k, pane.cursor, pane.size)
    }
    fn fit(&mut self) {
        self.zoom_start = None;
        self.zoom = 1.;
        self.pan = (0., 0.);
    }
    fn zoom_to(&mut self, k: f32) {
        self.scale(k, (0., 0.), self.pane(Default::default()).size)
    }
    fn scale(&mut self, k: f32, c: viewer::Pair, size: viewer::Pair) {
        self.zoom_start = None;
        let z = k.clamp(0.5, viewer::MAX);
        self.pan = viewer::zoom_around(self.pan, self.zoom, z, c, size);
        self.zoom = z;
    }
    fn stop_sound(&mut self) {
        for t in &mut self.tracks {
            t.audio = None
        }
    }
    fn sound(&mut self) {
        let mut master = None;
        for (i, t) in self.tracks.iter_mut().enumerate() {
            let audio_only = t.a.file_type == "audio";
            if t.ended || !t.fresh || (self.muted[i] && !audio_only) {
                t.audio = None;
                continue;
            }
            let volume = if self.muted[i] { 0. } else { self.volume };
            if t.audio.is_none() && self.playing {
                t.audio = Some(audio::Audio::new(
                    t.audio_path.clone(),
                    self.position,
                    self.speed,
                    volume,
                ));
            }
            if let Some(a) = &t.audio {
                if audio_only && let Some(ok) = a.completion() {
                    self.audio_failed = !ok;
                    t.ended = true;
                    if ok && self.known_duration {
                        self.position = self.duration
                    }
                    continue;
                }
                let pos = a.update(self.playing, volume);
                if master.is_none() {
                    master = pos
                }
            }
        }
        if self.playing
            && let Some(pos) = master
        {
            self.position = pos
        }
    }
    pub fn motion(&mut self, pos: Point<Pixels>, finish: bool, cx: &mut Context<Studio>) {
        if self.divider {
            self.ratio = fraction(&self.stage, pos.x).clamp(0.02, 0.98);
            self.divider = !finish
        } else if self.volume_drag {
            self.volume = fraction(&self.volume_region, pos.x);
            self.volume_drag = !finish
        } else if self.dragging {
            self.drag_seek(pos.x, finish)
        } else if let Some((start, t)) = self.press {
            let x = f32::from(pos.x - start.x);
            if self.zoom <= 1. && self.has_video() {
                if self.scrubbing || x.abs() > 4. {
                    self.scrubbing = true;
                    self.playing = false;
                    self.stop_sound();
                    if finish
                        || self
                            .last_seek
                            .is_none_or(|i| i.elapsed() > Duration::from_millis(75))
                    {
                        self.last_seek = Some(Instant::now());
                        let width = f32::from(self.stage.get().size.width).max(1.);
                        self.seek(seek_time(
                            (t / self.duration) as f32 + x / width,
                            self.duration,
                        ));
                    }
                } else if finish {
                    self.toggle()
                }
            }
            if finish {
                self.press = None;
                self.scrubbing = false
            }
        } else {
            return;
        }
        cx.notify();
    }

    pub fn frame(&self, id: &str) -> Option<Frame> {
        self.tracks.iter().find(|t| t.a.id == id)?.current.clone()
    }
    pub(crate) fn decode_failed(&self, id: &str) -> bool {
        self.tracks
            .iter()
            .any(|t| t.a.id == id && t.ended && !t.fresh)
    }
    pub fn has_video(&self) -> bool {
        !self.tracks.is_empty()
    }
    pub fn toggle(&mut self) {
        if !self.playing
            && ((self.known_duration && self.position >= self.duration)
                || self.tracks.iter().all(|t| t.ended))
        {
            self.seek(0.);
        }
        self.playing ^= true;
        self.sound();
        self.last = None;
    }
    pub fn clear(&mut self, cx: &mut App) {
        self.zoom_start = None;
        for t in self.tracks.drain(..) {
            if let Some(f) = t.current {
                cx.drop_image(f.pic, None);
            }
        }
        self.dragging = false;
        self.press = None;
        self.first = None;
        self.divider = false;
        self.volume_drag = false;
        self.ids.clear();
        self.playing = false;
    }
    fn seek(&mut self, t: f64) {
        self.stop_sound();
        self.audio_failed = false;
        self.position = t;
        self.last = None;
        for tr in &mut self.tracks {
            tr.fresh = tr.a.file_type == "audio";
            if !tr.fresh {
                tr.rx = stream(tr.a.clone(), t, false);
            }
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
            self.dragging = false;
            self.playing = self.resume_seek;
            self.last = None;
        }
    }
    pub fn poll(&mut self, cx: &mut App) -> bool {
        let mut changed = false;
        if let Some((start, pos)) = self.zoom_start {
            let t = (start.elapsed().as_secs_f32() / 0.16).min(1.);
            self.zoom_at(2. - (1. - t).powi(3), pos);
            if t < 1. {
                self.zoom_start = Some((start, pos))
            }
            changed = true;
        }
        if let Some((_, _, rx, frame)) = &mut self.hover {
            if let Ok(f) = rx.try_recv() {
                *frame = Some(f);
                changed = true
            }
        }
        if self.tracks.is_empty() {
            return changed;
        }
        if self.tracks[0].a.file_type == "audio" {
            if !self.playing {
                return changed;
            }
            self.sound();
            if self.tracks[0].ended {
                if self.repeat && !self.audio_failed {
                    self.seek(0.)
                } else {
                    self.playing = false;
                    self.stop_sound()
                }
            }
            return true;
        }
        let now = Instant::now();
        if self.playing && self.tracks.iter().all(|t| t.fresh || t.ended) {
            self.position += self
                .last
                .map_or(0., |i| now.duration_since(i).as_secs_f64())
                * self.speed;
        }
        self.last = Some(now);
        self.sound();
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
                self.stop_sound();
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
        let id = a.id.clone();
        div().size_full().child(
            d.id(SharedString::from(format!("hover-{id}")))
                .on_hover(cx.listener(move |s, over: &bool, _, cx| {
                    if !*over && s.player.hover.as_ref().is_some_and(|h| h.0 == id) {
                        if let Some((_, _, _, Some(f))) = s.player.hover.take() {
                            cx.drop_image(f.pic, None)
                        }
                        s.player.hover_time = None;
                        cx.notify();
                    }
                }))
                .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                    let player = &mut s.player;
                    if player
                        .hover_time
                        .is_some_and(|i| i.elapsed().as_millis() < 160)
                    {
                        return;
                    }
                    let b = region.get();
                    let p = (f32::from(e.position.x - b.origin.x)
                        / f32::from(b.size.width).max(1.))
                    .clamp(0., 1.);
                    player.hover_time = Some(Instant::now());
                    if let Some((_, _, _, Some(f))) = player.hover.take() {
                        cx.drop_image(f.pic, None);
                    }
                    player.hover =
                        Some((a.id.clone(), p, decode(a.clone(), 0., true, Some(p)), None));
                })),
        )
    }
    pub fn frame_action(&self, a: &Asset, f: Frame, action: &'static str) {
        let id = a.id.clone();
        let target = id.clone();
        let a = Arc::new(a.clone());
        let name = format!("{}-{:.3}.png", a.name, f.time);
        let root = self.library.root.clone();
        self.background(
            move || {
                let image = f.native(a)?.rgba()?;
                match action {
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
                    _ => {
                        let path = folio_core::thumbnails::set_cover(&root, &target, image)?;
                        Ok(FrameResult::Cover(root, path.into()))
                    }
                }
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
                {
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
            let first = self.player.first.clone();
            let compare = self.player.compare;
            self.player.clear(cx);
            if let Some((_, _, _, Some(f))) = self.player.hover.take() {
                cx.drop_image(f.pic, None);
            }
            let tracks: Vec<_> = items
                .iter()
                .filter(|a| matches!(a.file_type.as_str(), "video" | "audio"))
                .map(|a| {
                    let mut track = Track::new(a.clone(), 0.);
                    if let Some(path) = self.explore_audio(&a.id) {
                        track.audio_path = path;
                    }
                    track
                })
                .collect();
            let duration = shared_duration(tracks.iter().filter_map(|t| t.a.duration_sec));
            if items[0].file_type == "audio" {
                let file = items[0].clone();
                self.background(
                    move || Ok((file.id.clone(), audio::duration(&file.abs_path))),
                    |s, (id, d), _| {
                        if s.player.ids.first() == Some(&id)
                            && let Some(seconds) = d
                        {
                            s.player.duration = seconds;
                            s.player.known_duration = true;
                        }
                    },
                );
            }
            self.player = Player {
                compare,
                ids,
                tracks,
                known_duration: duration.is_some(),
                duration: duration.unwrap_or(1.),
                zoom: 1.,
                speed: 1.,
                first,
                volume: 0.8,
                muted: [false, true],
                ratio: 0.5,
                playing: true,
                ..Default::default()
            };
        }
        let p = &self.player;
        let audio_only = items[0].file_type == "audio";
        let single_image = !p.compare && items[0].file_type == "image";
        let fx = if single_image {
            self.marks.fx.clone()
        } else {
            media::Effects::default()
        };
        let native_size = fx.dimensions(&items[0]);
        let mut head = bar()
            .when(!single_image, |d| d.flex_wrap())
            .flex_shrink_0()
            .min_h(px(40.))
            .px_2()
            .bg(rgb(0x1d1d22))
            .child(div().flex_1().min_w_0().truncate().child(if p.compare {
                "双屏对比".into()
            } else {
                items[0].name.clone()
            }));
        if p.compare {
            head = head
                .child(button(
                    "split",
                    if p.split {
                        "左右并排"
                    } else {
                        "卷帘滑块"
                    },
                    cx,
                    |s, _, _| s.player.split ^= true,
                ))
                .child(button("swap", "A ⇄ B", cx, |s, _, _| {
                    s.player.swapped ^= true
                }));
        } else if !p.has_video() {
            if single_image {
                use annotations::tool;
                head = head
                    .child(
                        tool(
                            "mark-image",
                            "annotate",
                            "框选标注",
                            self.marks.drawing,
                            cx,
                            |s, _, _| {
                                if s.marks.drawing {
                                    s.marks.stop()
                                } else {
                                    s.marks.drawing = true;
                                    s.right = true;
                                    s.single = true;
                                    s.viewer.cancel();
                                    s.player.zoom_start = None
                                }
                            },
                        )
                        .relative()
                        .children(annotations::corner(self.marks.rows.len())),
                    )
                    .child(tool(
                        "mirror-image",
                        "flip",
                        "水平翻转",
                        fx.flip_x,
                        cx,
                        |s, _, _| {
                            s.marks.fx.flip_x ^= true;
                            s.viewer.cancel()
                        },
                    ))
                    .child(tool(
                        "rotate-image",
                        "rotate-right",
                        "顺时针旋转 90°",
                        false,
                        cx,
                        |s, _, _| {
                            s.marks.rotate();
                            s.player.fit();
                            s.viewer.cancel()
                        },
                    ))
                    .child(tool(
                        "actual-image",
                        "actual-size",
                        "原始大小 1:1",
                        false,
                        cx,
                        move |s, w, _| {
                            let (x, y) = s.player.pane(Default::default()).size;
                            if let Some((a, b)) = native_size
                                && x > 0.
                                && y > 0.
                            {
                                s.player.fit();
                                s.player.zoom = (a as f32 / x).max(b as f32 / y) / w.scale_factor();
                            }
                        },
                    ))
                    .child(tool(
                        "fit-image",
                        "fit",
                        "适应窗口",
                        false,
                        cx,
                        |s, _, _| s.player.fit(),
                    ))
                    .child(div().w(px(1.)).h(px(16.)).bg(rgba(0xffffff20)));
            }
            for (i, delta) in [-1, 1].into_iter().enumerate() {
                head = head.child(
                    button(("image-step", i), "", cx, move |s, _, _| {
                        s.step_image(delta)
                    })
                    .child(icon(if i == 0 { "left" } else { "right" })),
                );
            }
        }
        if !single_image {
            let native = items[usize::from(p.swapped)]
                .width
                .zip(items[usize::from(p.swapped)].height);
            head = head
                .child(button("fit-media", "适应", cx, |s, _, _| s.player.fit()))
                .child(button("zoom-out", "−", cx, |s, _, _| {
                    s.player.zoom_to(s.player.zoom / 1.2)
                }))
                .child(
                    div()
                        .w(px(60.))
                        .text_center()
                        .child(format!("{:.0}%", p.zoom * 100.)),
                )
                .child(button("zoom-in", "+", cx, |s, _, _| {
                    s.player.zoom_to(s.player.zoom * 1.2)
                }))
                .child(button("native", "1:1", cx, move |s, w, _| {
                    let stage = s.player.pane(Default::default()).size;
                    if let Some((x, y)) = native {
                        let scale = w.scale_factor();
                        s.player
                            .zoom_to((x as f32 / stage.0).max(y as f32 / stage.1) / scale)
                    }
                }));
        }
        let split = p.compare && p.split;
        let swapped = p.swapped;
        let ratio = p.ratio;
        let mut views = div().flex().relative().flex_1().min_h_0().overflow_hidden();
        for n in 0..items.len() {
            let index = if swapped { 1 - n } else { n };
            let a = &items[index];
            if audio_only {
                let p = &self.player;
                let mut waveform = bar().justify_center().h(px(112.)).gap_1();
                for i in 0..39 {
                    let height = 16. + (i * 37 % 73) as f32;
                    waveform = waveform.child(div().w(px(4.)).rounded_full().h(px(height)).bg(
                        rgb(if (i as f64 / 39.) < p.position / p.duration {
                            0x38bdf8
                        } else {
                            0x536380
                        }),
                    ));
                }
                let card = ui::inset()
                    .w_full()
                    .max_w(px(460.))
                    .items_center()
                    .child(waveform)
                    .child(
                        div()
                            .max_w_full()
                            .truncate()
                            .text_lg()
                            .child(a.name.clone()),
                    )
                    .child(format!(
                        "{}  ·  {}  ·  {}",
                        a.format,
                        if p.known_duration {
                            clock(p.duration)
                        } else {
                            "--:--".into()
                        },
                        ui::size_label(a)
                    ))
                    .when(p.audio_failed, |d| {
                        d.child("音频设备或解码不可用")
                            .child(self.actions(a, "audio", cx))
                    });
                views = views.items_center().justify_center().p_4().child(card);
                continue;
            }
            let context = a.clone();
            let video = a.file_type == "video";
            let mut surface = div()
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .size_full()
                .overflow_hidden()
                .bg(rgb(0x101014))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        if s.cg.open {
                            return;
                        }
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
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseDownEvent, w, cx| {
                        w.focus(&s.focus);
                        let p = &mut s.player;
                        if e.click_count == 2 && !video && !e.modifiers.alt {
                            p.press = None;
                            if p.zoom == 1. && p.pan == (0., 0.) {
                                p.zoom_start = Some((Instant::now(), e.position))
                            } else {
                                p.fit()
                            }
                            cx.stop_propagation()
                        } else if !video {
                            p.zoom_start = None;
                        } else if video && p.zoom <= 1. {
                            p.press = Some((e.position, p.position));
                        }
                        cx.notify()
                    }),
                );
            let p = &self.player;
            let visual = div()
                .relative()
                .left(px(p.pan.0))
                .top(px(p.pan.1))
                .flex_shrink_0()
                .size(relative(p.zoom));
            let track = p.tracks.iter().find(|t| t.a.id == a.id);
            if let Some(frame) = track.and_then(|t| t.current.as_ref()) {
                surface = surface.child(
                    visual.child(
                        img(frame.pic.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain),
                    ),
                )
            } else if self.cg.open && video {
                surface = if track.is_some_and(|t| t.ended) {
                    surface.child(
                        stack()
                            .items_center()
                            .gap_2()
                            .child("解码失败，可在浏览器播放")
                            .child(codecs::control(n + 2, cx))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                    )
                } else {
                    surface.child("正在启动播放…")
                };
            } else if video && !track.is_some_and(|t| t.ended) {
                surface = surface.child(visual.child(self.artwork(a, true)))
            } else {
                let tier = viewer::tier(
                    p.pane(Default::default()).size,
                    p.zoom,
                    self.decoder.scale_factor,
                );
                let picture = if video {
                    Some(media::Media::Fallback)
                } else {
                    self.decoder.effects(a, tier, fx.clone())
                };
                let content = match picture {
                    Some(media::Media::Picture(pic)) => {
                        let dim = pic.size(0);
                        let dimensions = native_size
                            .unwrap_or((i32::from(dim.width) as u32, i32::from(dim.height) as u32));
                        if single_image {
                            self.marks
                                .layer(Some((pic, dimensions)), p.zoom, p.pan, None, cx)
                                .into_any_element()
                        } else {
                            visual
                                .child(img(pic).size_full().object_fit(ObjectFit::Contain))
                                .into_any_element()
                        }
                    }
                    Some(media::Media::Fallback) => ui::fallback(a, n, cx)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .into_any_element(),
                    None => div().child("…").into_any_element(),
                };
                surface = surface.child(content);
            }
            if split {
                let width = if n == 0 { ratio } else { 1. - ratio };
                views = views.child(
                    div()
                        .relative()
                        .overflow_hidden()
                        .flex_shrink_0()
                        .h_full()
                        .w(relative(width))
                        .child(
                            div()
                                .absolute()
                                .when(n == 0, |d| d.left_0())
                                .when(n == 1, |d| d.right_0())
                                .h_full()
                                .w(relative(1. / width))
                                .child(surface),
                        ),
                );
            } else {
                views = views.child(
                    stack()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .child(div().flex_1().min_h_0().child(surface)),
                )
            }
        }
        if split {
            views = views.child(
                div()
                    .absolute()
                    .left(relative(ratio))
                    .ml(px(-16.))
                    .w(px(32.))
                    .h_full()
                    .flex()
                    .justify_center()
                    .items_center()
                    .cursor_col_resize()
                    .occlude()
                    .child(div().h_full().w(px(2.)).bg(rgb(0x7dd3fc)))
                    .child(
                        div()
                            .absolute()
                            .rounded_full()
                            .bg(rgb(0x38bdf8))
                            .w(px(18.))
                            .h(px(36.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child("↔"),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, _, _, cx| {
                            cx.stop_propagation();
                            s.player.divider = true
                        }),
                    ),
            )
        }
        let p = &self.player;
        if p.scrubbing || p.dragging {
            views = views.child(
                div()
                    .absolute()
                    .left(relative(0.46))
                    .bottom(px(45.))
                    .rounded_full()
                    .bg(rgba(0x000000bb))
                    .px_3()
                    .py_1()
                    .child(clock(p.position)),
            )
        }
        let mut sources: Vec<_> = items
            .iter()
            .map(|a| (a.file_type == "image").then(|| viewer::Source::File(a.clone(), fx.clone())))
            .collect();
        if swapped {
            sources.reverse()
        }
        let views = viewer::Surface {
            fit_size: None,
            region: p.stage.clone(),
            side: p.compare && !split,
            split: if split { ratio } else { 1. },
            sources,
            zoom: p.zoom,
            pan: p.pan,
        }
        .bind(views, cx, |s, pan| {
            s.player.zoom_start = None;
            s.player.pan = pan
        });
        let mut panel = stack()
            .flex_1()
            .min_w_0()
            .when(!audio_only, |d| d.child(head))
            .child(
                views.on_scroll_wheel(cx.listener(|s, e: &ScrollWheelEvent, _, cx| {
                    cx.stop_propagation();
                    if s.marks.drag.is_some() {
                        return;
                    }
                    s.player
                        .zoom_at(viewer::wheel(s.player.zoom, e, 0.5), e.position);
                    cx.notify()
                })),
            );
        if p.has_video() {
            let progress = (p.position / p.duration).clamp(0., 1.) as f32;
            let slider = |region: Region, f: f32| {
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .h(px(22.))
                    .cursor_pointer()
                    .child(measure(region))
                    .child(
                        div()
                            .w_full()
                            .rounded_full()
                            .bg(rgb(0x42434c))
                            .h(px(4.))
                            .child(
                                div()
                                    .rounded_full()
                                    .w(relative(f))
                                    .h_full()
                                    .bg(rgb(0x38bdf8)),
                            ),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(relative(f))
                            .ml(px(-5.))
                            .size(px(10.))
                            .rounded_full()
                            .bg(rgb(0xdff6ff)),
                    )
            };
            let mut tools =
                bar()
                    .bg(rgb(0x202026))
                    .px_2()
                    .py_1()
                    .flex_wrap()
                    .child(
                        button("play", "", cx, |s, _, _| s.player.toggle())
                            .child(icon(if p.playing { "pause" } else { "play" })),
                    )
                    .child(div().font_family("Consolas").text_xs().child(format!(
                        "{} / {}",
                        clock(p.position),
                        if p.known_duration {
                            clock(p.duration)
                        } else {
                            "--:--".into()
                        }
                    )))
                    .child(
                        slider(p.region.clone(), progress)
                            .id("timeline")
                            .flex_1()
                            .min_w(px(75.))
                            .mx_2()
                            .when_some(p.hint, |d, h| {
                                d.child(
                                    div()
                                        .absolute()
                                        .left(relative(h))
                                        .ml(px(-21.))
                                        .bottom(px(26.))
                                        .bg(rgb(0x34343f))
                                        .rounded_md()
                                        .px_2()
                                        .child(clock(h as f64 * p.duration)),
                                )
                            })
                            .on_hover(cx.listener(|s, over: &bool, _, cx| {
                                if !*over {
                                    s.player.hint = None;
                                    cx.notify()
                                }
                            }))
                            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                                s.player.hint = Some(fraction(&s.player.region, e.position.x));
                                cx.notify()
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|s, e: &MouseDownEvent, _, cx| {
                                    if !s.player.known_duration {
                                        return;
                                    }
                                    s.player.resume_seek = s.player.playing;
                                    s.player.stop_sound();
                                    s.player.playing = false;
                                    s.player.dragging = true;
                                    s.player.scrub(e.position.x);
                                    cx.notify()
                                }),
                            ),
                    );
            for (i, t) in p.tracks.iter().enumerate() {
                let label = if !p.compare {
                    ""
                } else if (t.a.id == items[0].id) ^ p.swapped {
                    "A"
                } else {
                    "B"
                };
                tools = tools.child(
                    button(("mute", i), "", cx, move |s, _, _| {
                        s.player.muted[i] ^= true
                    })
                    .child(icon(if p.muted[i] { "mute" } else { "volume" }))
                    .child(label),
                )
            }
            tools = tools.child(
                slider(p.volume_region.clone(), p.volume)
                    .w(px(68.))
                    .mx_2()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|s, e: &MouseDownEvent, _, cx| {
                            s.player.volume_drag = true;
                            s.player.volume = fraction(&s.player.volume_region, e.position.x);
                            cx.notify()
                        }),
                    ),
            );
            tools = tools
                .child(button("rate", format!("{}×", p.speed), cx, |s, _, _| {
                    let p = &mut s.player;
                    p.speed = if p.speed >= 2. { 0.5 } else { p.speed + 0.5 };
                    p.stop_sound()
                }))
                .child(
                    button("loop", "", cx, |s, _, _| s.player.repeat ^= true)
                        .child(icon("repeat").when(p.repeat, |i| i.text_color(rgb(0x38bdf8)))),
                );
            panel = panel.child(tools)
        }
        panel
    }
    pub fn step_image(&mut self, delta: isize) {
        let Some(mut pos) = self.current() else {
            return;
        };
        while let Some(n) = pos
            .checked_add_signed(delta)
            .filter(|n| *n < self.visible.len())
        {
            pos = n;
            let a = &self.library.assets[self.visible[n]];
            if a.file_type == "image" {
                self.selection.select(a.id.clone(), false);
                self.reveal = true;
                break;
            }
        }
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
        rate: 30.,
        scaled: false,
        pic: Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),
    };
    assert_eq!(frame.rgba().unwrap().get_pixel(1, 0).0, [178, 24, 13, 207]);
    assert_eq!(frame.pic.as_bytes(0).unwrap()[0], 13);
}

#[core::prelude::v1::test]
fn media_bounds_and_timecode() {
    let mut p = Player::default();
    p.stage
        .set(Bounds::new(Point::default(), size(px(800.), px(600.))));
    p.zoom_to(24.);
    assert_eq!(p.zoom, 16.);
    p.pan = (100., 100.);
    p.zoom_to(0.1);
    assert_eq!(p.zoom, 0.5);
    assert_eq!(p.pan, (3.125, 3.125));
    p.fit();
    assert_eq!(p.pan, (0., 0.));
    assert_eq!(clock(72.3), "01:12");
}

#[cfg(test)]
mod mov_tests;

#[core::prelude::v1::test]
fn video_sampling_timeline() {
    assert_eq!(sample_timestamps(Some(0.49), 10), [0.]);
    assert_eq!(sample_timestamps(None, 10), [0., 2., 5.]);
    assert_eq!(sample_timestamps(None, 2), [0., 2.]);
    assert!(sample_timestamps(Some(18.), 0).is_empty());
    assert_eq!(sample_timestamps(Some(18.), 1), [9.]);
    for (d, limit, n) in [
        (0.5, 10, 6),
        (10., 10, 6),
        (18., 10, 8),
        (60., 10, 8),
        (61., 20, 10),
        (120., 4, 4),
    ] {
        let times = sample_timestamps(Some(d), limit);
        assert_eq!(times.len(), n);
        for (i, t) in times.iter().enumerate() {
            assert!((t - (0.05 * d + i as f64 * 0.9 * d / (n - 1) as f64)).abs() < 1e-8);
        }
    }
    assert_eq!(format_ts(0.9), "00:01");
    assert_eq!(format_ts(78.), "01:18");
    assert_eq!(format_ts(3723.), "01:02:03");
}

#[core::prelude::v1::test]
fn video_cover_and_cancellation() {
    let dir = tempfile::tempdir().unwrap();
    let mut asset = media::local_record(
        &dir.path().join("missing.mp4"),
        "missing.mp4".into(),
        "video",
        "MP4".into(),
        0,
    );
    let stop = AtomicBool::new(false);
    assert_eq!(
        sample_frames_png(&asset, 10, 1024, &stop).err().unwrap(),
        "无法提取该视频画面，请确认文件未损坏或已安装 FFmpeg"
    );
    let path = dir.path().join("poster.png");
    image::RgbaImage::new(80, 160).save(&path).unwrap();
    asset.cover_path = Some(path.to_string_lossy().into_owned());
    asset.duration_sec = Some(30.);
    asset.fps = Some("24 fps".into());
    let sample = sample_frames_png(&asset, 10, 64, &stop).unwrap();
    assert!(sample.fallback_cover);
    assert_eq!(sample.duration, Some(30.));
    assert_eq!(sample.fps, Some(24.));
    assert_eq!(sample.frames.len(), 1);
    let pic = image::load_from_memory(&sample.frames[0].1).unwrap();
    assert_eq!((pic.width(), pic.height()), (32, 64));
    stop.store(true, Ordering::Release);
    assert_eq!(
        sample_frames_png(&asset, 10, 64, &stop).err().unwrap(),
        "已取消"
    );
}
