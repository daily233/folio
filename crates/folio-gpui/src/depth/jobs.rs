use super::{
    engine::{Estimator, MODEL, Onnx},
    *,
};
use crate::{controls, media, video};
use anyhow::{Context, Result, ensure};
use folio_core::models::{Asset, BoardItem};
use folio_gpui::Cache;
use gpui::RenderImage;
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{
        Arc, Condvar, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};
type Picture = Arc<RenderImage>;
#[derive(Default, Clone)]
pub struct Status {
    pub backend: &'static str,
    pub busy: bool,
    pub text: String,
    pub fraction: f32,
}
static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(|| {
    Mutex::new(Status {
        backend: "未下载",
        ..Default::default()
    })
});
static CANCEL: AtomicBool = AtomicBool::new(false);
static DIRTY: AtomicBool = AtomicBool::new(false);
pub fn changed(cx: &mut gpui::App, board: Option<&folio_core::models::Board>) -> bool {
    if let Some((lock, _)) = LazyLock::get(&QUEUE) {
        let mut q = lock.lock().unwrap();
        let active = |id: &str| {
            board.is_some_and(|b| b.items.iter().any(|i| i.id == id && i.depth_json.is_some()))
        };
        q.wanted.retain(|id, _| active(id));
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
pub(super) fn backend(v: &'static str) {
    STATUS.lock().unwrap().backend = v;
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

struct Job {
    a: Arc<Asset>,
    item: BoardItem,
    frame: Option<video::Frame>,
    params: DepthParams,
}
impl Job {
    fn key(&self, model: &str) -> String {
        let a = &self.a;
        serde_json::json!([
            a.id,
            a.modified_at,
            a.size_bytes,
            model,
            self.item.crop_json,
            self.item.flip_x,
            (a.file_type == "video").then(|| self
                .frame
                .as_ref()
                .map_or(0, |f| (f.time * 1000.).round() as i64))
        ])
        .to_string()
    }
    fn source(&self) -> Result<RgbaImage> {
        let img = if let Some(f) = &self.frame {
            image::DynamicImage::ImageRgba8(f.rgba().map_err(anyhow::Error::msg)?)
        } else if self.a.file_type == "video" {
            video::poster(self.a.clone()).context("无法解码视频")?
        } else {
            image::ImageReader::open(&self.a.abs_path)?
                .with_guessed_format()?
                .decode()?
        };
        Ok(media::Effects::from_item(&self.item, false)
            .geometry(img)
            .into_rgba8())
    }
    fn render(&self, full: bool, estimator: &impl Estimator) -> Result<RgbaImage> {
        type Entry = (Arc<DepthField>, Arc<RgbaImage>);
        static MAPS: LazyLock<Mutex<Cache<Entry>>> = LazyLock::new(|| Mutex::new(Cache::new(32)));
        let key = self.key(MODEL);
        let mut p = self.params;
        if full {
            p.view = DepthViewMode::PureDepth;
        }
        let mut image = None;
        let cached = MAPS.lock().unwrap().get(&key).cloned();
        let (map, small) = if let Some(m) = cached {
            m
        } else {
            let dir = estimator
                .persistent()
                .then(|| engine::root().ok().map(|p| p.join("maps")))
                .flatten();
            let src = self.source()?;
            let map = if let Some(map) = dir.as_ref().and_then(|dir| disk::read(dir, &key).ok()) {
                map
            } else {
                let map = estimator.infer(&src)?;
                if let Some(dir) = dir {
                    let _ = disk::write(&dir, &key, &map);
                }
                map
            };
            let m = Arc::new(map);
            let entry = (
                m,
                Arc::new(imageops::resize(
                    &src,
                    518,
                    518,
                    imageops::FilterType::Triangle,
                )),
            );
            MAPS.lock().unwrap().put(key, entry.clone());
            image = Some(src);
            entry
        };
        if !full {
            return Ok(map.render(&small, p));
        }
        let src = match image {
            Some(s) => s,
            None => self.source()?,
        };
        Ok(map.render(&src, p))
    }
}
#[derive(Default)]
struct Queue {
    pending: VecDeque<(String, Job)>,
    wanted: HashMap<String, String>,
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
            while q.pending.is_empty() {
                q = QUEUE.1.wait(q).unwrap();
            }
            q.pending.pop_front().unwrap()
        };
        let result = job.render(false, &Onnx);
        match result {
            Ok(pixels) => {
                if let media::Media::Picture(pic) = media::picture(pixels) {
                    let mut q = QUEUE.0.lock().unwrap();
                    if q.wanted.get(&job.item.id) == Some(&key) || job.frame.is_some() {
                        if let Some(old) = q.ready.insert(job.item.id, pic) {
                            q.retired.push(old);
                        }
                    }
                }
            }
            Err(e) => {
                if !status().busy {
                    progress(format!("{e:#}"), 0.)
                }
            }
        }
        DIRTY.store(true, Relaxed);
    }
}
pub fn preview(a: &Arc<Asset>, i: &BoardItem, frame: Option<video::Frame>) -> Option<Picture> {
    let params = DepthParams::parse(i.depth_json.as_deref());
    if !params.enabled || params.view == DepthViewMode::Original {
        return None;
    }
    let job = Job {
        a: a.clone(),
        item: i.clone(),
        frame,
        params,
    };
    let key = format!("{}{:?}", job.key(MODEL), params);
    let mut q = QUEUE.0.lock().unwrap();
    if q.wanted.get(&i.id) != Some(&key) {
        q.pending.retain(|(_, j)| j.item.id != i.id);
        q.wanted.insert(i.id.clone(), key.clone());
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
pub fn action(op: Action, a: Arc<Asset>, item: BoardItem) {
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
        let result = run(op, a, item);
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
fn run(op: Action, a: Arc<Asset>, item: BoardItem) -> Result<()> {
    use Action::*;
    let dialog = rfd::FileDialog::new();
    let params = DepthParams::parse(item.depth_json.as_deref());
    let stem = Path::new(&a.name)
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy();
    match op {
        Download | Import => {
            let local = if matches!(op, Import) {
                Some(
                    dialog
                        .add_filter("Depth Anything V2 Small", &["onnx"])
                        .pick_file()
                        .context("已取消")?,
                )
            } else {
                None
            };
            engine::setup(local)?;
            QUEUE.0.lock().unwrap().wanted.clear();
        }
        Copy | Png => {
            let output = if matches!(op, Png) {
                Some(
                    dialog
                        .set_file_name(format!("{stem}_depth.png"))
                        .add_filter("PNG", &["png"])
                        .save_file()
                        .context("已取消")?,
                )
            } else {
                None
            };
            let pixels = Job {
                a,
                item,
                frame: None,
                params,
            }
            .render(true, &Onnx)?;
            check()?;
            if let Some(path) = output {
                save(&pixels, &path)?
            } else {
                controls::clipboard(Some(pixels), &[])?
            }
        }
        Sequence | Mp4 => {
            let movie = matches!(op, Mp4);
            let path = if movie {
                dialog
                    .set_file_name(format!("{stem}_depth.mp4"))
                    .add_filter("MP4", &["mp4"])
                    .save_file()
            } else {
                dialog.pick_folder()
            }
            .context("已取消")?;
            export(&a, &item, params, &path, movie, &Onnx)?;
        }
        Cancel => {}
    }
    Ok(())
}
// Never truncate existing files, including aliases of the source.
fn save(img: &RgbaImage, path: &Path) -> Result<()> {
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
    img.write_to(&mut temp, image::ImageFormat::Png)?;
    temp.persist_noclobber(path)
        .context("文件已存在或无法保存")?;
    Ok(())
}
struct Process(Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn probe(a: &Asset) -> Result<(u32, u32, String)> {
    let out = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height,avg_frame_rate",
            "-of",
            "json",
            &a.abs_path,
        ])
        .output()?;
    ensure!(out.status.success(), "ffprobe 读取失败");
    let data: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let stream = &data["streams"][0];
    let rate = stream["avg_frame_rate"]
        .as_str()
        .filter(|r| *r != "0/0")
        .context("未知帧率")?;
    Ok((
        stream["width"].as_u64().context("width")? as u32,
        stream["height"].as_u64().context("height")? as u32,
        rate.into(),
    ))
}
fn frames(a: &Asset, mut emit: impl FnMut(RgbaImage) -> Result<()>) -> Result<()> {
    #[cfg(windows)]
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
        Command::new("ffmpeg")
            .args([
                "-nostdin",
                "-v",
                "error",
                "-xerror",
                "-noautorotate",
                "-i",
                &a.abs_path,
                "-map",
                "0:v:0",
                "-vsync",
                "0",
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
    loop {
        check()?;
        let mut frame = RgbaImage::new(w, h);
        if pipe.read(&mut frame.as_flat_samples_mut().samples[..1])? == 0 {
            break;
        }
        pipe.read_exact(&mut frame.as_flat_samples_mut().samples[1..])?;
        emit(frame)?;
    }
    ensure!(decoder.0.wait()?.success(), "视频解码失败");
    Ok(())
}
fn export(
    a: &Asset,
    item: &BoardItem,
    p: DepthParams,
    path: &Path,
    movie: bool,
    est: &impl Estimator,
) -> Result<()> {
    export_frames(a, item, p, path, movie, est, |emit| frames(a, emit))
}
fn export_frames(
    a: &Asset,
    item: &BoardItem,
    mut p: DepthParams,
    path: &Path,
    movie: bool,
    est: &impl Estimator,
    decode: impl FnOnce(&mut dyn FnMut(RgbaImage) -> Result<()>) -> Result<()>,
) -> Result<()> {
    p.view = DepthViewMode::PureDepth;
    let fx = media::Effects::from_item(item, false);
    let mut count = 0;
    let mut encoder: Option<(Process, tempfile::NamedTempFile, (u32, u32))> = None;
    let guidance = "无法使用 FFmpeg H.264 编码，请导出 PNG 序列";
    let expected = a.duration_sec.unwrap_or(0.) * video::fps(a);
    if movie {
        ensure!(!path.exists(), "请选择新文件名");
    }
    decode(&mut |frame| {
        check()?;
        let src = fx.geometry(frame.into()).into_rgba8();
        let depth = est.infer(&src)?.render(&src, p);
        check()?;
        count += 1;
        if movie {
            let (w, h) = depth.dimensions();
            if encoder.is_none() {
                let rate = probe(a).map(|v| v.2).or_else(|_| {
                    a.fps
                        .as_ref()
                        .map(|_| video::fps(a).to_string())
                        .context("未知帧率，请导出 PNG 序列")
                })?;
                let tmp = tempfile::Builder::new()
                    .suffix(".mp4")
                    .tempfile_in(path.parent().unwrap())?;
                let fmt = if w % 2 == 0 && h % 2 == 0 {
                    "yuv420p"
                } else {
                    "yuv444p"
                };
                let child = Command::new("ffmpeg")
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
                        "-c:v",
                        "libx264",
                        "-pix_fmt",
                        fmt,
                    ])
                    .arg(tmp.path())
                    .stdin(Stdio::piped())
                    .spawn()
                    .context(guidance)?;
                encoder = Some((Process(child), tmp, (w, h)));
            }
            let (child, _, dims) = encoder.as_mut().unwrap();
            ensure!(*dims == (w, h), "帧尺寸变化");
            child
                .0
                .stdin
                .as_mut()
                .unwrap()
                .write_all(depth.as_raw())
                .context(guidance)?;
        } else {
            save(&depth, &path.join(format!("frame_{count:06}.png")))?;
        }
        progress(
            format!("已导出 {count} 帧"),
            count as f32 / expected.max(count as f64) as f32,
        );
        Ok(())
    })?;
    ensure!(count > 0, "没有可用画面");
    if let Some((mut child, tmp, _)) = encoder {
        drop(child.0.stdin.take());
        ensure!(child.0.wait()?.success(), guidance);
        check()?;
        tmp.persist_noclobber(path)?;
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
            grayscale: false,
            crop_json: Some(r#"{"x":0,"y":0,"w":0.5,"h":1}"#.into()),
            grade_json: None,
            depth_json: None,
            note_text: String::new(),
        };
        Job {
            a: Arc::new(a),
            item,
            frame: None,
            params: DepthParams::default(),
        }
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
        let key = job.key(MODEL);
        assert_ne!(key, job.key("other"));
        job.render(false, &fake).unwrap();
        job.params.view = DepthViewMode::Overlay;
        job.params.gamma = 1.2;
        job.render(false, &fake).unwrap();
        let image = job.render(true, &fake).unwrap();
        assert_eq!(fake.0.get(), 1);
        assert_eq!(image.dimensions(), (20, 15));
        assert!(image[(0, 0)][0] > image[(19, 0)][0]);
        assert!(save(&image, &path).is_err());
        let dst = dir.path().join("depth.png");
        save(&image, &dst).unwrap();
        assert_eq!(image::open(dst).unwrap().into_rgba8(), image);
        assert_eq!(fs::read(path).unwrap(), before);
        Arc::make_mut(&mut job.a).modified_at = "later".into();
        assert_ne!(key, job.key(MODEL));
        let key = job.key(MODEL);
        Arc::make_mut(&mut job.a).size_bytes += 1;
        assert_ne!(key, job.key(MODEL));
        let key = job.key(MODEL);
        job.item.flip_x = false;
        assert_ne!(key, job.key(MODEL));
        let key = job.key(MODEL);
        job.item.crop_json = None;
        assert_ne!(key, job.key(MODEL));
        Arc::make_mut(&mut job.a).file_type = "video".into();
        job.frame = Some(video::Frame::test_frame(0.));
        let first = job.key(MODEL);
        job.frame = Some(video::Frame::test_frame(0.04));
        assert_ne!(first, job.key(MODEL));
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
            &fake,
            |emit| {
                for v in [10, 250, 50] {
                    emit(RgbaImage::from_pixel(30, 11, Rgba([v, 0, 0, 255])))?;
                }
                Ok(())
            },
        )
        .unwrap();
        for (i, v) in [245, 5, 205].into_iter().enumerate() {
            let img = image::open(dir.path().join(format!("frame_{:06}.png", i + 1)))
                .unwrap()
                .into_rgba8();
            assert_eq!(img.dimensions(), (15, 11));
            assert_eq!(img[(0, 0)].0, [v, v, v, 255]);
        }
        assert_eq!(fs::read(source).unwrap(), b"untouched");
    }
    #[test]
    fn ordered_sequence() {
        if ["ffmpeg", "ffprobe"]
            .iter()
            .any(|bin| Command::new(bin).arg("-version").output().is_err())
        {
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
            Command::new("ffmpeg")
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
        export(&job.a, &job.item, job.params, dir.path(), false, &fake).unwrap();
        assert_eq!(fake.0.get(), 3);
        for (i, v) in [15u8, 200, 100].into_iter().enumerate() {
            let img = image::open(dir.path().join(format!("frame_{:06}.png", i + 1)))
                .unwrap()
                .into_rgba8();
            assert_eq!(img.dimensions(), (24, 32));
            assert!(img[(0, 0)][0].abs_diff(v) < 6);
        }
        let mp4 = dir.path().join("out.mp4");
        export(&job.a, &job.item, job.params, &mp4, true, &fake).unwrap();
        let output = fixture(&mp4);
        assert_eq!(probe(&output.a).unwrap(), (24, 32, "5/1".into()));
        let mut frames_out = vec![];
        frames(&output.a, |img| {
            frames_out.push(img[(0, 0)][0]);
            Ok(())
        })
        .unwrap();
        assert_eq!(frames_out.len(), 3);
        assert!(frames_out[0] < frames_out[2] && frames_out[2] < frames_out[1]);
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}
