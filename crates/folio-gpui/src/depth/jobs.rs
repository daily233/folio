use super::{
    engine::{Estimator, Onnx},
    *,
};
use crate::{controls, media, video};
use anyhow::{Context, Result, ensure};
use folio_core::models::{Asset, BoardItem};

use gpui::RenderImage;
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    path::Path,
    process::{Child, Stdio},
    sync::{
        Arc, Condvar, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};
type Picture = Arc<RenderImage>;
#[derive(Default, Clone)]
pub struct Status {
    providers: [&'static str; 3],
    selected: Option<DepthModel>,
    pub busy: bool,
    pub text: String,
    pub fraction: f32,
}
impl Status {
    fn preview_result(&mut self, model: DepthModel, message: String) {
        if !self.busy && self.selected.is_none_or(|m| m == model) {
            self.text = message;
            self.fraction = 0.;
        }
    }
    fn select(&mut self, m: DepthModel) {
        self.selected = Some(m);
        self.preview_result(m, String::new());
    }
    fn preferred(&self, video: bool) -> DepthModel {
        if video && (self.providers[2] != "未下载" || self.providers.iter().all(|p| *p == "未下载"))
        {
            return DepthModel::SmallFp16;
        }
        if self.providers[0] == "未下载" && self.providers[1] != "未下载" {
            DepthModel::Large
        } else {
            DepthModel::Base
        }
    }
}
pub(crate) fn select_model(m: DepthModel) {
    STATUS.lock().unwrap().select(m);
    DIRTY.store(true, Relaxed);
}
pub(super) fn preview_result(m: DepthModel, message: String) {
    STATUS.lock().unwrap().preview_result(m, message);
    DIRTY.store(true, Relaxed);
}
pub(crate) fn default_model(video: bool) -> DepthModel {
    for m in [DepthModel::Base, DepthModel::Large, DepthModel::SmallFp16] {
        if !video && m == DepthModel::SmallFp16 {
            continue;
        }
        if provider(m) == "未下载" && engine::model(m).is_ok_and(|path| path.is_file()) {
            let mut s = STATUS.lock().unwrap();
            if s.providers[m as usize] == "未下载" {
                s.providers[m as usize] = "已下载";
            }
        }
    }
    status().preferred(video)
}
#[test]
fn preview_status_and_selection() {
    use DepthModel::*;
    let mut s = Status {
        providers: ["未下载", "CPU", "已下载"],
        text: "missing".into(),
        fraction: 0.75,
        ..Default::default()
    };
    assert_eq!(s.preferred(false), Large);
    assert_eq!(s.preferred(true), SmallFp16);
    assert_eq!(
        DepthParams::initial(true, SmallFp16).quality,
        DepthQuality::Fast
    );
    assert_eq!(
        DepthParams::initial(false, Base).quality,
        DepthQuality::Fine1080
    );
    s.select(Large);
    assert!(s.text.is_empty() && s.fraction == 0.);
    s.preview_result(Base, "late error".into());
    assert!(s.text.is_empty());
    s.preview_result(Large, "old".into());
    s.preview_result(Large, String::new());
    assert!(s.text.is_empty());
    s.busy = true;
    s.text = "export".into();
    s.fraction = 0.5;
    s.select(Base);
    s.preview_result(Base, String::new());
    assert_eq!((s.text.as_str(), s.fraction), ("export", 0.5));
    s.providers[0] = "CPU";
    assert_eq!(s.preferred(false), Base);
    s.providers = ["未下载"; 3];
    assert_eq!(s.preferred(false), Base);
    assert_eq!(s.preferred(true), SmallFp16);
    s.providers[0] = "CPU";
    assert_eq!(s.preferred(true), Base);
}
static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(|| {
    Mutex::new(Status {
        providers: ["未下载"; 3],
        ..Default::default()
    })
});
static CANCEL: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);
pub fn changed(cx: &mut gpui::App, board: Option<&folio_core::models::Board>) -> bool {
    if let Some((lock, _)) = LazyLock::get(&QUEUE) {
        let mut q = lock.lock().unwrap();
        let active = |id: &str| {
            board.is_some_and(|b| {
                b.items
                    .iter()
                    .any(|i| i.id == id && (i.depth_json.is_some() || i.kind == "video"))
            })
        };
        q.wanted.retain(|id, _| active(id));
        if q.ahead.as_ref().is_some_and(|j| !active(&j.item.id)) {
            q.ahead = None
        }
        q.pending.retain(|(_, j)| active(&j.item.id));
        let mut retired = std::mem::take(&mut q.retired);
        q.ready.retain(|id, pic| {
            if active(id) {
                true
            } else {
                retired.push(pic.clone());
                false
            }
        });
        drop(q);
        for pic in retired {
            cx.drop_image(pic, None);
        }
    }
    DIRTY.swap(false, Relaxed)
}
pub fn status() -> Status {
    STATUS.lock().unwrap().clone()
}
pub(crate) fn provider(m: DepthModel) -> &'static str {
    STATUS.lock().unwrap().providers[m as usize]
}
pub(super) fn backend(m: DepthModel, v: &'static str) {
    STATUS.lock().unwrap().providers[m as usize] = v;
    DIRTY.store(true, Relaxed)
}
pub(super) fn progress(text: String, fraction: f32) {
    let mut s = STATUS.lock().unwrap();
    s.text = text;
    s.fraction = unit(fraction);
    DIRTY.store(true, Relaxed)
}
pub(super) fn check() -> Result<()> {
    ensure!(!CANCEL.load(Relaxed), "已取消");
    Ok(())
}

pub(crate) fn decoder_installed() {
    if let Some((queue, _)) = LazyLock::get(&QUEUE) {
        queue.lock().unwrap().wanted.clear();
    }
    let mut s = STATUS.lock().unwrap();
    if !s.busy {
        s.text.clear();
        s.fraction = 0.;
    }
    DIRTY.store(true, Relaxed);
}
pub(crate) fn collage_pixels(
    a: Arc<Asset>,
    item: BoardItem,
    frame: Option<video::Frame>,
    gray: bool,
) -> Result<RgbaImage> {
    collage_with_model(a, item, frame, gray, engine::verified_model)
}
fn collage_with_model(
    a: Arc<Asset>,
    item: BoardItem,
    frame: Option<video::Frame>,
    gray: bool,
    ready: impl FnOnce(DepthModel) -> bool,
) -> Result<RgbaImage> {
    let params = DepthParams::parse(item.depth_json.as_deref());
    let frame = frame
        .map(|f| f.native(a.clone()))
        .transpose()
        .map_err(anyhow::Error::msg)?;
    let fx = media::Effects::from_item(&item, gray);
    let job = Job {
        playing: false,
        epoch: cache::generation(),
        a,
        item,
        frame,
        params,
    };
    if params.enabled && params.view != DepthViewMode::Original && ready(params.model) {
        job.render(Output::Collage(fx), &Onnx(params))
    } else {
        Ok(fx.finish(job.source()?))
    }
}
enum Output {
    Preview,
    Matte,
    Collage(media::Effects),
}
#[derive(Clone)]
struct Job {
    playing: bool,
    epoch: u64,
    a: Arc<Asset>,
    item: BoardItem,
    frame: Option<video::Frame>,
    params: DepthParams,
}
impl Job {
    fn key(&self) -> String {
        format!(
            "{}:{:?}",
            self.stream_key(),
            self.frame.as_ref().map(video::Frame::index)
        )
    }
    fn stream_key(&self) -> String {
        stream_id(
            &self.a,
            &self.item,
            self.params,
            self.frame.is_some(),
            self.playing,
        )
    }
    fn prefetch(&self, estimator: &impl Estimator) -> Result<()> {
        let Some(frame) = &self.frame else {
            return Ok(());
        };
        let stream = self.stream_key();
        let index = Some(frame.index());
        if cache::has_live_frame(&stream, index) {
            return Ok(());
        }
        let src = self.source()?;
        let preview = fusion::fit(src.dimensions(), 640, 640, false);
        let map = estimator.playback(&src)?;
        cache::save_frame(
            self.epoch,
            &self.a,
            stream,
            index,
            Some(preview),
            Arc::new(map),
        );
        Ok(())
    }
    fn source(&self) -> Result<RgbaImage> {
        self.source_at(self.playing)
    }
    fn source_at(&self, preview: bool) -> Result<RgbaImage> {
        let img = if let Some(f) = &self.frame {
            let native;
            let f = if preview {
                f
            } else {
                native = f.native(self.a.clone()).map_err(anyhow::Error::msg)?;
                &native
            };
            image::DynamicImage::ImageRgba8(f.rgba().map_err(anyhow::Error::msg)?)
        } else if self.a.file_type == "video" {
            if let Some(path) = &self.a.cover_path {
                image::ImageReader::open(path)?
                    .with_guessed_format()?
                    .decode()?
            } else {
                video::poster(self.a.clone()).context("无法解码视频")?
            }
        } else {
            image::ImageReader::open(&self.a.abs_path)?
                .with_guessed_format()?
                .decode()?
        };
        Ok(media::Effects::from_item(&self.item, false)
            .geometry(img)
            .into_rgba8())
    }
    fn render(&self, output: Output, estimator: &impl Estimator) -> Result<RgbaImage> {
        let epoch = self.epoch;
        let mut p = self.params;
        if matches!(output, Output::Matte) {
            p.view = DepthViewMode::PureDepth;
        }
        let live = self.playing && self.frame.is_some() && matches!(output, Output::Preview);
        let video = self.a.file_type == "video";
        let key = self.key();
        let stream = self.stream_key();
        let index = self.frame.as_ref().map(video::Frame::index);
        let photo_key = format!("{}:{key}", self.a.abs_path);
        if !video && let Some(entry) = cache::still(&photo_key) {
            if matches!(output, Output::Preview) {
                return Ok(entry.0.render(&entry.1, p));
            }
            let src = self.source()?;
            let src = if let Output::Collage(fx) = output {
                fx.finish(src)
            } else {
                src
            };
            return Ok(entry.0.render(&src, p));
        }
        let cached = if live {
            cache::live_frame(&stream, index)
        } else {
            None
        };
        // A pure cache hit needs no decoder pixel copy, crop or RGB resample.
        if let Some((map, (w, h))) = &cached
            && p.view == DepthViewMode::PureDepth
        {
            return Ok(map.render_mode(&RgbaImage::new(*w, *h), p, true));
        }
        let cached = if video && !live {
            cache::precise_frame(&stream, index)
        } else {
            cached.map(|v| v.0)
        };
        // Keep the same decoder geometry (including crop rounding) across pause/resume.
        let realtime =
            live || (video && matches!(output, Output::Preview) && p.quality == DepthQuality::Fast);
        let src = self.source_at(realtime)?;
        let small = if matches!(output, Output::Preview) || !video {
            let edge = if live { 640 } else { 1280 };
            let (w, h) = fusion::fit(src.dimensions(), edge, edge, false);
            Some(imageops::resize(
                &src,
                w,
                h,
                if video {
                    imageops::FilterType::Triangle
                } else {
                    imageops::FilterType::CatmullRom
                },
            ))
        } else {
            None
        };

        let map = if let Some(map) = cached {
            map
        } else {
            // Decoded video frames never touch disk. Posters use the still-file format.
            let dir = if self.frame.is_none() && estimator.persistent() {
                engine::root().ok().map(|p| p.join("maps"))
            } else {
                None
            };
            let map = if realtime {
                estimator.playback(&src)?
            } else if let Some(map) = dir
                .as_ref()
                .and_then(|d| disk::read(d, &self.a, &key, epoch).ok())
            {
                map
            } else {
                let map = if video {
                    estimator.video(&src)?
                } else {
                    estimator.infer(&src)?
                };
                if let Some(dir) = dir {
                    let _ = disk::write(&dir, &self.a, &key, &map, epoch);
                }
                map
            };
            let map = Arc::new(map);
            if video {
                cache::save_frame(
                    epoch,
                    &self.a,
                    stream,
                    index,
                    live.then(|| small.as_ref().unwrap().dimensions()),
                    map.clone(),
                );
            }
            map
        };
        let small = small.map(Arc::new);
        if !video {
            cache::save_still(
                epoch,
                &self.a,
                photo_key,
                (map.clone(), small.clone().unwrap()),
            );
        }
        match output {
            Output::Preview => Ok(map.composite(small.as_ref().unwrap(), p, live, video)),
            Output::Collage(fx) => Ok(map.render(&fx.finish(src), p)),
            Output::Matte => Ok(map.render(&src, p)),
        }
    }
}

fn stream_id(a: &Asset, item: &BoardItem, params: DepthParams, frame: bool, live: bool) -> String {
    let quality = if live {
        serde_json::json!("live392")
    } else {
        serde_json::json!(params.quality)
    };
    let legacy = serde_json::json!([
        a.id,
        a.modified_at,
        a.size_bytes,
        params.model.hash(),
        quality,
        (!frame).then_some(&a.cover_path),
        frame,
        item.crop_json,
        item.flip_x,
    ])
    .to_string();
    let legacy = if item.flip_y {
        format!("{legacy}:flip-y")
    } else {
        legacy
    };
    if frame {
        format!("{}:{legacy}", a.abs_path)
    } else {
        legacy
    }
}
pub(crate) fn cached_segments(a: &Asset, item: &BoardItem, frames: f64) -> Vec<(f32, f32)> {
    let p = DepthParams::parse(item.depth_json.as_deref());
    if !p.enabled {
        return vec![];
    }
    cache::segments(&stream_id(a, item, p, true, true), frames)
}

pub(crate) fn purge(p: Purge) {
    if !p.all && p.ids.is_empty() && p.paths.is_empty() {
        return;
    }
    if let Some((queue, _)) = LazyLock::get(&QUEUE) {
        let mut q = queue.lock().unwrap();
        if q.ahead.as_ref().is_some_and(|j| p.matches(&j.a)) {
            q.ahead = None
        }
        q.pending.retain(|(_, j)| !p.matches(&j.a));
        let removed: Vec<_> = q
            .wanted
            .iter()
            .filter(|(_, (_, _, a))| p.matches(a))
            .map(|(id, _)| id.clone())
            .collect();
        for id in removed {
            q.wanted.remove(&id);
            if let Some(pic) = q.ready.remove(&id) {
                q.retired.push(pic);
            }
        }
    }
    cache::purge(&p);
    video::purge_probe(&p);
    DIRTY.store(true, Relaxed);
    let clear_all = p.all;
    let cleanup = move || {
        if let Ok(root) = engine::root() {
            let _ = disk::purge(&root.join("maps"), &p);
        }
    };
    // Settings already runs in a background task. Finish before reporting success.
    if clear_all {
        cleanup();
    } else {
        std::thread::spawn(cleanup);
    }
}
#[derive(Default)]
struct Queue {
    ahead: Option<Job>,
    pending: VecDeque<(String, Job)>,
    wanted: HashMap<String, (String, String, Arc<Asset>)>,
    ready: HashMap<String, Picture>,
    retired: Vec<Picture>,
}
static QUEUE: LazyLock<(Mutex<Queue>, Condvar)> = LazyLock::new(|| {
    std::thread::spawn(worker);
    (Mutex::default(), Condvar::new())
});
fn worker() {
    loop {
        let (key, job) = {
            let mut q = QUEUE.0.lock().unwrap();
            while q.pending.is_empty() && q.ahead.is_none() {
                q = QUEUE.1.wait(q).unwrap();
            }
            if let Some(entry) = q.pending.pop_front() {
                entry
            } else {
                let job = q.ahead.take().unwrap();
                drop(q);
                // Warm only the rolling depth cache. Never display a future frame early.
                let _ = job.prefetch(&Onnx(job.params));
                continue;
            }
        };
        let result = if job.params.enabled && job.params.view != DepthViewMode::Original {
            job.render(Output::Preview, &Onnx(job.params))
        } else {
            job.source()
                .map(|src| media::Effects::from_item(&job.item, false).finish(src))
        };
        match result {
            Ok(pixels) => {
                preview_result(job.params.model, String::new());
                if let media::Media::Picture(pic) = media::picture(pixels) {
                    let mut q = QUEUE.0.lock().unwrap();
                    if q.wanted
                        .get(&job.item.id)
                        .is_some_and(|(stream, wanted, _)| {
                            wanted == &key
                                || (job.playing
                                    && job.frame.is_some()
                                    && stream == &job.stream_key())
                        })
                    {
                        if let Some(old) = q.ready.insert(job.item.id, pic) {
                            q.retired.push(old);
                        }
                    }
                }
            }
            Err(e) => {
                preview_result(job.params.model, format!("{e:#}"));
            }
        }
        DIRTY.store(true, Relaxed);
    }
}
pub fn preview(
    a: &Arc<Asset>,
    i: &BoardItem,
    frame: Option<video::Frame>,
    global: bool,
    playing: bool,
    next: Option<video::Frame>,
) -> Option<Picture> {
    let params = DepthParams::parse(i.depth_json.as_deref());
    if (!params.enabled || params.view == DepthViewMode::Original)
        && (frame.is_none()
            || !(global
                || i.grayscale
                || i.flip_x
                || i.flip_y
                || i.crop_json.is_some()
                || i.grade_json.is_some()))
    {
        return None;
    }
    if playing && frame.is_none() {
        return QUEUE.0.lock().unwrap().ready.get(&i.id).cloned();
    }
    let mut item = i.clone();
    item.grayscale |= global;
    let job = Job {
        playing,
        epoch: cache::generation(),
        a: a.clone(),
        item,
        frame,
        params,
    };
    let key = format!(
        "{}{:?}{:?}{}",
        job.key(),
        params,
        i.grade_json,
        job.item.grayscale
    );
    let mut q = QUEUE.0.lock().unwrap();
    if q.wanted
        .get(&i.id)
        .is_none_or(|(_, wanted, _)| wanted != &key)
    {
        let stream = job.stream_key();
        if q.wanted.get(&i.id).is_none_or(|(old, _, _)| *old != stream)
            && let Some(pic) = q.ready.remove(&i.id)
        {
            q.retired.push(pic);
        }
        q.pending.retain(|(_, j)| j.item.id != i.id);
        q.wanted
            .insert(i.id.clone(), (stream, key.clone(), a.clone()));
        if playing && params.enabled && params.view != DepthViewMode::Original {
            q.ahead = next.map(|f| Job {
                frame: Some(f),
                ..job.clone()
            })
        } else if q.ahead.as_ref().is_some_and(|j| j.item.id == i.id) {
            q.ahead = None
        }
        q.pending.push_back((key, job));
        QUEUE.1.notify_one();
    }
    q.ready.get(&i.id).cloned()
}
#[derive(Clone, Copy)]
pub enum Action {
    Download,
    Import,
    Copy,
    Png,
    Sequence,
    Mp4,
    Cancel,
}
fn export_stem(name: &str) -> String {
    let clean = |v: &str| {
        v.chars()
            .filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c))
            .collect::<String>()
    };
    let stem = clean(
        Path::new(name)
            .file_stem()
            .and_then(|v| v.to_str())
            .unwrap_or("video"),
    );
    format!("{}_depth", stem.trim_end_matches([' ', '.']))
}
pub fn action(
    op: Action,
    done: std::sync::mpsc::Sender<crate::Completion>,
    a: Arc<Asset>,
    item: BoardItem,
) {
    if matches!(op, Action::Cancel) {
        CANCEL.store(true, Relaxed);
        return;
    }
    let mut s = STATUS.lock().unwrap();
    if s.busy {
        return;
    }
    s.busy = true;
    s.text = "准备中…".into();
    s.fraction = 0.;
    CANCEL.store(false, Relaxed);
    std::thread::spawn(move || {
        let result = run(op, done.clone(), a, item);
        let toast = match &result {
            Ok(()) => match op {
                Action::Copy => "深度图已复制",
                Action::Download | Action::Import => "深度模型已就绪",
                _ => "深度导出完成",
            },
            Err(e) if e.to_string() == "已取消" => "已取消",
            Err(_) => "深度任务失败，请查看面板提示",
        };
        let _ = done.send(Box::new(move |s, _| {
            s.toast = Some((toast, std::time::Instant::now()))
        }));
        let mut s = STATUS.lock().unwrap();
        s.busy = false;
        match result {
            Ok(()) => {
                s.text = "完成".into();
                s.fraction = 1.;
            }
            Err(e) => {
                s.text = format!("{e:#}");
                s.fraction = 0.;
            }
        }
        DIRTY.store(true, Relaxed);
    });
}
fn run(
    op: Action,
    done: std::sync::mpsc::Sender<crate::Completion>,
    a: Arc<Asset>,
    item: BoardItem,
) -> Result<()> {
    use Action::*;
    let dialog = rfd::FileDialog::new();
    let params = DepthParams::parse(item.depth_json.as_deref());
    let stem = export_stem(&a.name);
    match op {
        Download | Import => {
            let local = if matches!(op, Import) {
                Some(
                    dialog
                        .add_filter("Depth Anything V2", &["onnx"])
                        .pick_file()
                        .context("已取消")?,
                )
            } else {
                None
            };
            engine::setup(params.model, local)?;
            QUEUE.0.lock().unwrap().wanted.clear();
        }
        Copy | Png => {
            let output = if matches!(op, Png) {
                Some(
                    dialog
                        .set_file_name(format!("{stem}.png"))
                        .add_filter("PNG", &["png"])
                        .save_file()
                        .context("已取消")?,
                )
            } else {
                None
            };
            let output = output
                .map(|p| destination(&done, &p, &[&a.abs_path]))
                .transpose()?;
            progress("正在生成深度图…".into(), 0.);
            let pixels = Job {
                playing: false,
                epoch: cache::generation(),
                a: a.clone(),
                item,
                frame: None,
                params,
            }
            .render(Output::Matte, &Onnx(params))?;
            check()?;
            if let Some((path, policy)) = output {
                save(&pixels, &path, policy, &[&a.abs_path])?
            } else {
                controls::clipboard(Some(pixels), &[])?
            }
        }
        Sequence | Mp4 => {
            let movie = matches!(op, Mp4);
            if movie {
                encoder_path()?;
            }
            let path = if movie {
                dialog
                    .set_file_name(format!("{stem}.mp4"))
                    .add_filter("MP4", &["mp4"])
                    .save_file()
            } else {
                dialog.pick_folder()
            }
            .context("已取消")?;
            let (path, stem, policy) = if movie {
                let (path, policy) = destination(&done, &path, &[&a.abs_path])?;
                (path, stem, policy)
            } else {
                let (stem, policy) = conflict::sequence(&done, &path, &stem, &[&a.abs_path])?;
                (path, stem, policy)
            };
            export(
                &a,
                &item,
                params,
                &path,
                movie,
                policy,
                &stem,
                &Onnx(params),
            )?;
        }
        Cancel => {}
    }
    Ok(())
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConflictPolicy {
    #[default]
    Increment,
    Overwrite,
}
impl ConflictPolicy {
    fn commit(
        self,
        mut temp: tempfile::NamedTempFile,
        path: &Path,
        sources: &[&str],
    ) -> Result<()> {
        if self == Self::Overwrite {
            conflict::protect(path, sources)?;
            temp.persist(path)?;
            return Ok(());
        }
        let mut candidate = path.to_owned();
        for n in 1u64.. {
            match temp.persist_noclobber(&candidate) {
                Ok(_) => return Ok(()),
                Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => temp = e.file,
                Err(e) => return Err(e.into()),
            }
            candidate = conflict::numbered(path, n)?;
        }
        unreachable!()
    }
}
pub(crate) fn save(
    img: &RgbaImage,
    path: &Path,
    policy: ConflictPolicy,
    sources: &[&str],
) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().context("路径无效")?)?;
    img.write_to(&mut temp, image::ImageFormat::Png)?;
    policy.commit(temp, path, sources)
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

// The pipe owner may be blocked in read_exact/write_all. Keep the child
// separately accessible so a failed peer or cancellation can interrupt I/O.
type Managed = Arc<Mutex<Process>>;
#[derive(Default)]
struct Pipeline {
    children: Mutex<Vec<std::sync::Weak<Mutex<Process>>>>,
    failure: Mutex<Option<anyhow::Error>>,
    stopped: AtomicBool,
}
impl Pipeline {
    fn track(&self, process: Process) -> Managed {
        let child = Arc::new(Mutex::new(process));
        let mut children = self.children.lock().unwrap();
        children.push(Arc::downgrade(&child));
        if self.stopped.load(Relaxed) {
            let _ = child.lock().unwrap().0.kill();
        }
        child
    }
    fn fail(&self, e: anyhow::Error) {
        self.failure.lock().unwrap().get_or_insert(e);
        self.stopped.store(true, Relaxed);
        for child in self
            .children
            .lock()
            .unwrap()
            .iter()
            .filter_map(|c| c.upgrade())
        {
            let _ = child.lock().unwrap().0.kill();
        }
    }
    fn active(&self) -> Result<()> {
        check()?;
        ensure!(!self.stopped.load(Relaxed), "流水线已停止");
        Ok(())
    }
    fn stage(&self, run: impl FnOnce() -> Result<()>) {
        if let Err(e) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("视频处理线程异常")))
        {
            self.fail(e)
        }
    }
    fn run<T: Send, U: Send>(
        &self,
        decode: impl FnOnce(&mut dyn FnMut(T) -> Result<()>) -> Result<()> + Send,
        mut infer: impl FnMut(T) -> Result<U>,
        mut output: impl FnMut(U) -> Result<()> + Send,
    ) -> Result<()> {
        use std::sync::mpsc::{RecvTimeoutError, sync_channel};
        let (tx, rx) = sync_channel(2);
        let (out, frames) = sync_channel(2);
        std::thread::scope(|scope| {
            let (finish, watch) = sync_channel::<()>(1);
            scope.spawn(move || {
                while let Err(RecvTimeoutError::Timeout) =
                    watch.recv_timeout(std::time::Duration::from_millis(40))
                {
                    if let Err(e) = check() {
                        self.fail(e);
                        break;
                    }
                }
            });
            let reader = scope.spawn(move || {
                self.stage(|| {
                    decode(&mut |frame| {
                        self.active()?;
                        tx.send(frame)
                            .map_err(|_| anyhow::anyhow!("推理队列已关闭"))
                    })
                })
            });
            let writer = scope.spawn(move || {
                self.stage(|| {
                    while let Ok(frame) = frames.recv() {
                        self.active()?;
                        output(frame)?
                    }
                    Ok(())
                })
            });
            self.stage(|| {
                while let Ok(frame) = rx.recv() {
                    self.active()?;
                    let result = infer(frame)?;
                    out.send(result)
                        .map_err(|_| anyhow::anyhow!("编码队列已关闭"))?;
                }
                Ok(())
            });
            drop(rx);
            drop(out);
            reader.join().unwrap();
            writer.join().unwrap();
            drop(finish);
        });
        check()?;
        if let Some(e) = self.failure.lock().unwrap().take() {
            return Err(e);
        }
        Ok(())
    }
}
fn wait_child(p: &Managed) -> Result<bool> {
    loop {
        check()?;
        if let Some(status) = p.lock().unwrap().0.try_wait()? {
            return Ok(status.success());
        }
        std::thread::sleep(std::time::Duration::from_millis(10))
    }
}
const SOFTWARE: &str = "libx264";
const GUIDANCE: &str = "无法使用 FFmpeg H.264 编码，请导出 PNG 序列";
fn codec_args(codec: &str) -> Vec<&str> {
    let mut args = vec!["-c:v", codec];
    if codec == SOFTWARE {
        args.extend(["-preset", "veryfast", "-crf", "18"])
    }
    args
}
fn choose_codec(mut probe: impl FnMut(&'static str) -> bool) -> &'static str {
    ["h264_nvenc", "h264_amf", "h264_qsv"]
        .into_iter()
        .find(|c| probe(c))
        .unwrap_or(SOFTWARE)
}
fn cached_codec(binary: &Path) -> Result<&'static str> {
    static CACHE: Mutex<Option<(std::path::PathBuf, &'static str)>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap();
    if let Some((path, c)) = &*cache
        && path == binary
    {
        return Ok(*c);
    }
    let codec = choose_codec(|codec| {
        if check().is_err() {
            return false;
        }
        let Ok(child) = video::command(binary)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=size=640x480:rate=30",
                "-frames:v",
                "1",
            ])
            .args(codec_args(codec))
            .args(["-pix_fmt", "yuv420p", "-f", "null", "-"])
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        let mut child = Process(child);
        let start = std::time::Instant::now();
        while start.elapsed().as_secs() < 4 && check().is_ok() {
            match child.0.try_wait() {
                Ok(Some(s)) => return s.success(),
                Err(_) => return false,
                _ => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        }
        false
    });
    check()?;
    *cache = Some((binary.to_owned(), codec));
    Ok(codec)
}
fn encoder_path() -> Result<std::path::PathBuf> {
    video::find_ffmpeg()
        .or_else(|| {
            video::codecs::missing();
            None
        })
        .context("导出 MP4 需要 FFmpeg，请下载内置解码器")
}
fn probe(a: &Asset) -> Result<(u32, u32, String)> {
    if let Some(info) = video::probe(&a.abs_path) {
        let (w, h) = info.dimensions(false);
        return Ok((w, h, info.rate.unwrap_or_else(|| video::fps(a).to_string())));
    }
    let meta = folio_core::video_meta::inspect(Path::new(&a.abs_path), &a.format);
    let (w, h) = (
        meta.width
            .or(a.width)
            .context("无法读取视频宽度，请安装 FFprobe")?,
        meta.height
            .or(a.height)
            .context("无法读取视频高度，请安装 FFprobe")?,
    );
    ensure!(
        (1..=40_000_000).contains(&(u64::from(w) * u64::from(h))),
        "视频尺寸无效"
    );
    Ok((w, h, video::fps(a).to_string()))
}
fn frames(
    pipe_state: &Pipeline,
    a: &Asset,
    mut emit: impl FnMut(RgbaImage) -> Result<()>,
) -> Result<()> {
    #[cfg(windows)]
    if video::find_ffmpeg().is_none()
        || !video::probe(&a.abs_path).is_some_and(|i| i.alpha || i.rotated)
    {
        let mut sent = false;
        let mut outcome = Ok(());
        let decoded = crate::mf::stream(&a.abs_path, 0., |w, h, mut data, _, _| {
            sent = true;
            for px in data.chunks_exact_mut(4) {
                px.swap(0, 2)
            }
            outcome = RgbaImage::from_raw(w, h, data)
                .context("帧尺寸错误")
                .and_then(&mut emit);
            outcome.is_ok()
        });
        if sent {
            return outcome.and(decoded);
        }
    }
    let (w, h, _) = probe(a).context("需要安装 FFmpeg 和 ffprobe")?;
    ensure!(w > 0 && h > 0);
    let mut decoder = Process(
        video::command(&video::find_ffmpeg().context("视频解码需要 FFmpeg，请下载内置解码器")?)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-protocol_whitelist",
                "file",
                "-i",
                &a.abs_path,
                "-map",
                "0:v:0",
                "-fps_mode",
                "passthrough",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let mut pipe = decoder.0.stdout.take().unwrap();
    let decoder = pipe_state.track(decoder);
    loop {
        check()?;
        let mut frame = RgbaImage::new(w, h);
        if pipe.read(&mut frame.as_flat_samples_mut().samples[..1])? == 0 {
            break;
        }
        pipe.read_exact(&mut frame.as_flat_samples_mut().samples[1..])?;
        emit(frame)?;
    }
    ensure!(wait_child(&decoder)?, "视频解码失败");
    Ok(())
}
fn export(
    a: &Asset,
    item: &BoardItem,
    p: DepthParams,
    path: &Path,
    movie: bool,
    policy: ConflictPolicy,
    stem: &str,
    est: &impl Estimator,
) -> Result<()> {
    let codec = if movie {
        cached_codec(&encoder_path()?)?
    } else {
        SOFTWARE
    };
    let attempt = |codec| {
        export_frames(
            a,
            item,
            p,
            path,
            movie,
            policy,
            stem,
            est,
            codec,
            |pipeline, emit| frames(pipeline, a, emit),
        )
    };
    match attempt(codec) {
        Err(e) if codec != SOFTWARE && e.to_string() == GUIDANCE => {
            check()?;
            progress("硬件编码失败，改用 CPU…".into(), 0.);
            attempt(SOFTWARE)
        }
        result => result,
    }
}
fn export_frames(
    a: &Asset,
    item: &BoardItem,
    mut p: DepthParams,
    path: &Path,
    movie: bool,
    policy: ConflictPolicy,
    stem: &str,
    est: &impl Estimator,
    codec: &str,
    decode: impl FnOnce(&Pipeline, &mut dyn FnMut(RgbaImage) -> Result<()>) -> Result<()> + Send,
) -> Result<()> {
    p.view = DepthViewMode::PureDepth;
    let fx = media::Effects::from_item(item, false);
    let mut count = 0;
    let mut encoder: Option<(
        Managed,
        std::process::ChildStdin,
        tempfile::NamedTempFile,
        (u32, u32),
    )> = None;
    let guidance = GUIDANCE;
    let binary = movie.then(encoder_path).transpose()?;
    progress("正在读取视频…".into(), 0.);
    let info = video::probe(&a.abs_path);
    let rate = info
        .as_ref()
        .and_then(|v| v.rate.clone())
        .unwrap_or_else(|| video::fps(a).to_string());
    let expected = info
        .as_ref()
        .and_then(|v| v.duration)
        .or(a.duration_sec)
        .unwrap_or(0.)
        * info
            .as_ref()
            .and_then(video::Info::fps)
            .unwrap_or_else(|| video::fps(a));

    let pipeline = Pipeline::default();
    let start = std::time::Instant::now();
    pipeline.run(
        |emit| decode(&pipeline, emit),
        |frame| {
            let src = fx.geometry(frame.into()).into_rgba8();
            let map = est.video(&src)?;
            Ok((src, map))
        },
        |(src, map)| {
            let depth = map.composite(&src, p, false, true);
            check()?;
            count += 1;
            if movie {
                let (w, h) = depth.dimensions();
                if encoder.is_none() {
                    let tmp = tempfile::Builder::new()
                        .suffix(".mp4")
                        .tempfile_in(path.parent().unwrap())?;
                    let fmt = if w % 2 == 0 && h % 2 == 0 {
                        "yuv420p"
                    } else {
                        "yuv444p"
                    };
                    let mut child = video::command(binary.as_deref().context(guidance)?)
                        .args([
                            "-y",
                            "-v",
                            "error",
                            "-f",
                            "rawvideo",
                            "-pix_fmt",
                            "rgba",
                            "-s",
                            &format!("{w}x{h}"),
                            "-framerate",
                            &rate,
                            "-i",
                            "pipe:0",
                            "-an",
                        ])
                        .args(codec_args(if fmt == "yuv420p" { codec } else { SOFTWARE }))
                        .args(["-pix_fmt", fmt])
                        .arg(tmp.path())
                        .stdin(Stdio::piped())
                        .spawn()
                        .context(guidance)?;
                    let stdin = child.stdin.take().unwrap();
                    encoder = Some((pipeline.track(Process(child)), stdin, tmp, (w, h)));
                }
                let (_, stdin, _, dims) = encoder.as_mut().unwrap();
                ensure!(*dims == (w, h), "帧尺寸变化");
                stdin.write_all(depth.as_raw()).context(guidance)?;
            } else {
                save(
                    &depth,
                    &path.join(format!("{stem}_{count:06}.png")),
                    policy,
                    &[&a.abs_path],
                )?;
            }
            progress(
                format!(
                    "已导出 {count} 帧 · {:.1} fps",
                    count as f64 / start.elapsed().as_secs_f64().max(0.001)
                ),
                count as f32 / expected.max(count as f64) as f32,
            );
            Ok(())
        },
    )?;
    ensure!(count > 0, "没有可用画面");
    if let Some((child, stdin, tmp, _)) = encoder {
        drop(stdin);
        ensure!(wait_child(&child)?, guidance);
        check()?;
        policy.commit(tmp, path, &[&a.abs_path])?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs};
    #[derive(Default)]
    struct Fake(Cell<usize>);
    impl Estimator for Fake {
        fn infer(&self, src: &RgbaImage) -> Result<DepthField> {
            self.0.set(self.0.get() + 1);
            Ok(DepthField {
                width: 2,
                height: 1,
                values: vec![
                    src[(0, 0)][0] as f32 / 255.,
                    src[(src.width() - 1, 0)][0] as f32 / 255.,
                ],
            })
        }
    }
    fn fixture(path: &Path) -> Job {
        let a:Asset=serde_json::from_value(serde_json::json!({
 "id":path.to_string_lossy(),"name":"test","relativePath":"","absPath":path.to_string_lossy(),"folderId":"","fileType":"image","format":"png","sizeBytes":100,"rating":0,"pinned":false,"tags":[],"note":"","palette":[],"syncStatus":"","modifiedAt":"today"
 })).unwrap();
        let item = BoardItem {
            id: "item".into(),
            asset_id: Some(a.id.clone()),
            kind: "image".into(),
            x: 0.,
            y: 0.,
            width: 10.,
            height: 10.,
            z_index: 1,
            flip_x: true,
            flip_y: false,
            grayscale: false,
            crop_json: Some(r#"{"x":0,"y":0,"w":0.5,"h":1}"#.into()),
            grade_json: None,
            depth_json: None,
            note_text: String::new(),
        };
        Job {
            playing: false,
            epoch: cache::generation(),
            a: Arc::new(a),
            item,
            frame: None,
            params: DepthParams::default(),
        }
    }
    #[test]
    fn conflict_aliases_and_concurrent_increment() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("original.png");
        fs::write(&path, b"protected").unwrap();
        let alias = dir.path().join("alias.png");
        fs::hard_link(&path, &alias).unwrap();
        let image = RgbaImage::new(2, 2);
        let source = path.to_str().unwrap();
        assert!(save(&image, &alias, ConflictPolicy::Overwrite, &[source]).is_err());
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| save(&image, &path, ConflictPolicy::Increment, &[source]).unwrap());
            }
        });
        for n in 1..=4 {
            assert!(dir.path().join(format!("original_{n}.png")).is_file());
        }
        assert_eq!(fs::read(path).unwrap(), b"protected");
    }
    #[test]
    fn missing_model_preserves_original_effects() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.png");
        RgbaImage::from_fn(40, 15, |x, y| Rgba([x as u8 * 4, y as u8 * 7, 20, 255]))
            .save(&path)
            .unwrap();
        let mut job = fixture(&path);
        job.params.enabled = true;
        job.params.view = DepthViewMode::PureDepth;
        job.item.depth_json = Some(serde_json::to_string(&job.params).unwrap());
        job.item.flip_y = true;
        job.item.grade_json = Some(r#"{"exposure":1}"#.into());
        let expected = media::Effects::from_item(&job.item, true)
            .original(&job.a.abs_path)
            .unwrap();
        let mut checked = false;
        let out = collage_with_model(job.a, job.item, None, true, |_| {
            checked = true;
            false
        })
        .unwrap();
        assert!(checked);
        assert_eq!(out.dimensions(), (20, 15));
        assert_eq!(out, expected);
    }
    #[test]
    fn original_resolution_and_reuse() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("src.png");
        RgbaImage::from_fn(40, 15, |x, _| Rgba([(x * 5) as u8, 0, 0, 255]))
            .save(&path)
            .unwrap();
        let before = fs::read(&path).unwrap();
        let mut job = fixture(&path);
        let fake = Fake::default();
        let key = job.key();
        job.params.model = DepthModel::Large;
        assert_ne!(key, job.key());
        job.params.model = DepthModel::Base;
        job.params.quality = DepthQuality::Fast;
        assert_ne!(key, job.key());
        job.params.quality = DepthQuality::Fine1080;
        job.render(Output::Preview, &fake).unwrap();
        job.params.view = DepthViewMode::Overlay;
        job.params.gamma = 1.2;
        job.render(Output::Preview, &fake).unwrap();
        let image = job.render(Output::Matte, &fake).unwrap();
        assert_eq!(fake.0.get(), 1);
        assert_eq!(image.dimensions(), (20, 15));
        assert!(image[(0, 0)][0] > image[(19, 0)][0]);
        assert!(save(&image, &path, ConflictPolicy::Overwrite, &[&job.a.abs_path]).is_err());
        let dst = dir.path().join("depth.png");
        fs::write(&dst, b"keep").unwrap();
        for n in 1..=2 {
            save(&image, &dst, ConflictPolicy::Increment, &[]).unwrap();
            assert_eq!(
                image::open(dir.path().join(format!("depth_{n}.png")))
                    .unwrap()
                    .into_rgba8(),
                image
            );
        }
        assert_eq!(fs::read(&dst).unwrap(), b"keep");
        save(&image, &dst, ConflictPolicy::Overwrite, &[&job.a.abs_path]).unwrap();
        assert_eq!(image::open(dst).unwrap().into_rgba8(), image);
        assert_eq!(fs::read(path).unwrap(), before);
        Arc::make_mut(&mut job.a).modified_at = "later".into();
        assert_ne!(key, job.key());
        let key = job.key();
        Arc::make_mut(&mut job.a).size_bytes += 1;
        assert_ne!(key, job.key());
        let key = job.key();
        job.item.flip_y = true;
        assert_ne!(key, job.key());
        let key = job.key();
        job.item.flip_x = false;
        assert_ne!(key, job.key());
        let key = job.key();
        job.item.crop_json = None;
        assert_ne!(key, job.key());
        Arc::make_mut(&mut job.a).file_type = "video".into();
        job.frame = Some(video::Frame::test_frame(0.));
        let first = job.key();
        job.frame = Some(video::Frame::test_frame(0.04));
        assert_ne!(first, job.key());
    }
    #[test]
    fn jitter_and_live_to_precise_switch() {
        struct Modes {
            fast: Fake,
            precise: Fake,
        }
        impl Estimator for Modes {
            fn playback(&self, s: &RgbaImage) -> Result<DepthField> {
                self.fast.infer(s)
            }
            fn infer(&self, s: &RgbaImage) -> Result<DepthField> {
                self.precise.infer(s)
            }
        }
        let modes = Modes {
            fast: Fake::default(),
            precise: Fake::default(),
        };
        let mut j = fixture(Path::new("jitter.mov"));
        Arc::make_mut(&mut j.a).file_type = "video".into();
        j.params.quality = DepthQuality::Fine1080;
        j.playing = true;
        j.frame = Some(video::Frame::test_frame(0.0331));
        let key = j.key();
        assert_eq!(j.frame.as_ref().unwrap().index(), 1);
        j.render(Output::Preview, &modes).unwrap();
        j.frame = Some(video::Frame::test_frame(0.0335));
        j.params.invert = true;
        assert_eq!(key, j.key());
        j.render(Output::Preview, &modes).unwrap();
        assert_eq!((modes.fast.0.get(), modes.precise.0.get()), (1, 0));
        j.playing = false;
        assert_ne!(key, j.key());
        j.render(Output::Preview, &modes).unwrap();
        j.frame = Some(video::Frame::test_frame(0.067));
        j.render(Output::Matte, &modes).unwrap();
        assert_eq!((modes.fast.0.get(), modes.precise.0.get()), (1, 2));
    }
    #[test]
    fn cover_and_paused_frame() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cover.png");
        RgbaImage::from_pixel(40, 15, Rgba([12, 24, 36, 255]))
            .save(&path)
            .unwrap();
        let mut job = fixture(&dir.path().join("movie.mp4"));
        Arc::make_mut(&mut job.a).file_type = "video".into();
        let poster = job.key();
        Arc::make_mut(&mut job.a).cover_path = Some(path.to_string_lossy().into_owned());
        assert_ne!(poster, job.key());
        assert_eq!(job.source().unwrap()[(0, 0)].0, [12, 24, 36, 255]);
        let preview = job.render(Output::Preview, &Fake::default()).unwrap();
        assert_eq!(preview.dimensions(), (20, 15));
        job.frame = Some(video::Frame::test_frame(0.));
        let frame = job.key();
        assert_ne!(poster, frame);
        Arc::make_mut(&mut job.a).cover_path = None;
        assert_eq!(job.key(), frame);
        assert_eq!(job.source().unwrap().dimensions(), (1, 1));
    }
    #[test]
    fn depth_names() {
        let stem = export_stem("shot01.mov");
        assert_eq!(stem, "shot01_depth");
        assert_eq!(export_stem("a.b.png"), "a.b_depth");
        let tmp = tempfile::tempdir().unwrap();
        for ext in ["png", "mp4", "sequence"] {
            let base = if ext == "sequence" {
                format!("{stem}_000001")
            } else {
                stem.clone()
            };
            let ext = if ext == "sequence" { "png" } else { ext };
            let path = tmp.path().join(format!("{base}.{ext}"));
            fs::write(&path, b"existing").unwrap();
            for policy in [ConflictPolicy::Increment, ConflictPolicy::Overwrite] {
                let mut t = tempfile::NamedTempFile::new_in(tmp.path()).unwrap();
                t.write_all(b"new").unwrap();
                policy.commit(t, &path, &[]).unwrap();
                assert_eq!(
                    fs::read(tmp.path().join(format!("{base}_1.{ext}"))).unwrap(),
                    b"new"
                );
                assert_eq!(
                    fs::read(&path).unwrap(),
                    if policy == ConflictPolicy::Increment {
                        &b"existing"[..]
                    } else {
                        &b"new"[..]
                    }
                );
            }
        }
    }
    #[test]
    fn next_frame_is_inferred_once() {
        let mut j = fixture(Path::new("ahead-clip.mp4"));
        Arc::make_mut(&mut j.a).file_type = "video".into();
        j.frame = Some(video::Frame::test_frame(0.04));
        j.playing = true;
        let est = Fake::default();
        j.prefetch(&est).unwrap();
        j.prefetch(&est).unwrap();
        j.render(Output::Preview, &est).unwrap();
        assert_eq!(est.0.get(), 1);
    }
    #[test]
    fn cancel_reaps_child() {
        let Some(bin) = video::find_ffmpeg() else {
            return;
        };
        let pipeline = Pipeline::default();
        let process = pipeline.track(Process(
            video::command(&bin)
                .args([
                    "-v",
                    "error",
                    "-re",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=size=64x64",
                    "-t",
                    "30",
                    "-f",
                    "null",
                    "-",
                ])
                .spawn()
                .unwrap(),
        ));
        pipeline.fail(anyhow::anyhow!("已取消"));
        assert!(!wait_child(&process).unwrap());
        assert!(process.lock().unwrap().0.try_wait().unwrap().is_some());
    }
    #[test]
    fn codec_selection_and_fallback() {
        let mut probes = vec![];
        assert_eq!(
            choose_codec(|c| {
                probes.push(c);
                c == "h264_qsv"
            }),
            "h264_qsv"
        );
        assert_eq!(probes, ["h264_nvenc", "h264_amf", "h264_qsv"]);
        assert_eq!(choose_codec(|_| true), "h264_nvenc");
        assert_eq!(
            codec_args(choose_codec(|_| false)),
            ["-c:v", "libx264", "-preset", "veryfast", "-crf", "18"]
        );
        for c in probes {
            assert_eq!(codec_args(c), ["-c:v", c])
        }
    }
    #[test]
    fn concurrent_pipeline_order() {
        let main = std::thread::current().id();
        let mut ids = vec![];
        Pipeline::default()
            .run(
                |send| {
                    for i in 0..48 {
                        send((i, std::thread::current().id()))?
                    }
                    Ok(())
                },
                |(i, reader)| {
                    assert_ne!(reader, main);
                    assert_eq!(main, std::thread::current().id());
                    Ok((i, reader))
                },
                |(i, reader)| {
                    assert_ne!(reader, std::thread::current().id());
                    assert_ne!(main, std::thread::current().id());
                    ids.push(i);
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(ids, (0..48).collect::<Vec<_>>())
    }
    #[test]
    fn pipeline_stops_on_cancel_and_stage_errors() {
        for failure in ["decode", "infer", "write", "已取消"] {
            let pipeline = Pipeline::default();
            let result = pipeline.run(
                |send| {
                    for i in 0..10000 {
                        ensure!(i != 7 || failure != "decode", "decode");
                        send(i)?
                    }
                    Ok(())
                },
                |i| {
                    ensure!(i != 7 || failure != "infer", "infer");
                    Ok(i)
                },
                |i| {
                    if i == 7 && failure == "已取消" {
                        pipeline.fail(anyhow::anyhow!("已取消"))
                    }
                    ensure!(i != 7 || failure != "write", "write");
                    Ok(())
                },
            );
            assert_eq!(result.unwrap_err().to_string(), failure);
        }
    }
    #[test]
    fn sequence_without_media_tools() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.mp4");
        fs::write(&source, b"untouched").unwrap();
        let mut job = fixture(&source);
        job.params.view = DepthViewMode::Original;
        job.params.invert = true;
        let fake = Fake::default();
        export_frames(
            &job.a,
            &job.item,
            job.params,
            dir.path(),
            false,
            ConflictPolicy::Increment,
            "shot01_depth",
            &fake,
            SOFTWARE,
            |_, emit| {
                for v in [10, 250, 50] {
                    emit(RgbaImage::from_pixel(30, 11, Rgba([v, 0, 0, 255])))?;
                }
                Ok(())
            },
        )
        .unwrap();
        for (i, v) in [245, 5, 205].into_iter().enumerate() {
            let img = image::open(dir.path().join(format!("shot01_depth_{:06}.png", i + 1)))
                .unwrap()
                .into_rgba8();
            assert_eq!(img.dimensions(), (15, 11));
            assert_eq!(img[(0, 0)].0, [v, v, v, 255]);
        }
        assert_eq!(fs::read(source).unwrap(), b"untouched");
    }
    #[test]
    fn ordered_sequence() {
        let Some(bin) = video::find_ffmpeg() else {
            return;
        };
        if video::find_ffprobe().is_none() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("input.mp4");
        for (i, v) in [15, 200, 100].into_iter().enumerate() {
            RgbaImage::from_pixel(48, 32, Rgba([v, v, v, 255]))
                .save(dir.path().join(format!("in{i}.png")))
                .unwrap();
        }
        assert!(
            video::command(&bin)
                .args(["-v", "error", "-framerate", "5", "-i"])
                .arg(dir.path().join("in%d.png"))
                .args(["-pix_fmt", "yuv420p", "-c:v", "libx264"])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let bytes = fs::read(&path).unwrap();
        let job = fixture(&path);
        let fake = Fake::default();
        export(
            &job.a,
            &job.item,
            job.params,
            dir.path(),
            false,
            ConflictPolicy::Increment,
            "shot01_depth",
            &fake,
        )
        .unwrap();
        assert_eq!(fake.0.get(), 3);
        for (i, v) in [15u8, 200, 100].into_iter().enumerate() {
            let img = image::open(dir.path().join(format!("shot01_depth_{:06}.png", i + 1)))
                .unwrap()
                .into_rgba8();
            assert_eq!(img.dimensions(), (24, 32));
            assert!(img[(0, 0)][0].abs_diff(v) < 6);
        }
        let mp4 = dir.path().join("out.mp4");
        export(
            &job.a,
            &job.item,
            job.params,
            &mp4,
            true,
            ConflictPolicy::Increment,
            "shot01_depth",
            &fake,
        )
        .unwrap();
        let output = fixture(&mp4);
        assert_eq!(probe(&output.a).unwrap(), (24, 32, "5/1".into()));
        let mut frames_out = vec![];
        frames(&Pipeline::default(), &output.a, |img| {
            frames_out.push(img[(0, 0)][0]);
            Ok(())
        })
        .unwrap();
        assert_eq!(frames_out.len(), 3);
        assert!(frames_out[0] < frames_out[2] && frames_out[2] < frames_out[1]);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}
