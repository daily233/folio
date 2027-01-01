use folio_core::models::Asset;
use folio_gpui::Cache;
use gpui::*;
use std::{
    collections::HashSet,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
};

#[derive(Default, Debug, Clone)]
#[cfg_attr(test, derive(PartialEq))]
pub struct Effects {
    pub(crate) turns: u8,
    pub(crate) flip_x: bool,
    pub(crate) flip_y: bool,
    grayscale: bool,
    pub(crate) crop: Option<String>,
    grade: Option<String>,
}
impl Effects {
    pub fn from_item(item: &folio_core::models::BoardItem, global: bool) -> Self {
        Self {
            turns: 0,
            flip_x: item.flip_x,
            flip_y: item.flip_y,
            grayscale: item.grayscale || global,
            crop: item.crop_json.clone(),
            grade: item.grade_json.clone(),
        }
    }
    fn crop_rect(&self, a: u32, b: u32) -> (u32, u32, u32, u32) {
        let Some(json) = &self.crop else {
            return (0, 0, a, b);
        };
        let [x, y, w, h] = super::board::crop(json);
        let left = ((a as f64 * x) as u32).min(a.saturating_sub(1));
        let top = ((b as f64 * y) as u32).min(b.saturating_sub(1));
        (
            left,
            top,
            ((a as f64 * w) as u32).max(1).min(a - left),
            ((b as f64 * h) as u32).max(1).min(b - top),
        )
    }
    pub(crate) fn dimensions(&self, a: &Asset) -> Option<(u32, u32)> {
        let (_, _, w, h) = self.crop_rect(a.width?, a.height?);
        (w > 0 && h > 0).then_some(if self.turns % 2 == 1 { (h, w) } else { (w, h) })
    }
    pub(crate) fn geometry(&self, mut decoded: image::DynamicImage) -> image::DynamicImage {
        if self.crop.is_some() {
            let (x, y, w, h) = self.crop_rect(decoded.width(), decoded.height());
            decoded = decoded.crop_imm(x, y, w, h);
        }
        decoded = match self.turns {
            1 => decoded.rotate90(),
            2 => decoded.rotate180(),
            3 => decoded.rotate270(),
            _ => decoded,
        };
        if self.flip_x {
            decoded = decoded.fliph();
        }
        if self.flip_y {
            decoded = decoded.flipv();
        }
        decoded
    }
    pub(crate) fn finish(&self, mut pixels: image::RgbaImage) -> image::RgbaImage {
        super::grade::Grade::parse(self.grade.as_deref()).apply(&mut pixels, self.grayscale);
        pixels
    }
    pub fn original(&self, path: &str) -> anyhow::Result<image::RgbaImage> {
        let image = image::ImageReader::open(path)?
            .with_guessed_format()?
            .decode()?;
        Ok(self.finish(self.geometry(image).into_rgba8()))
    }
}
pub(crate) fn picture(mut pixels: image::RgbaImage) -> Media {
    for pixel in pixels.pixels_mut() {
        pixel.0.swap(0, 2)
    }
    Media::Picture(Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])))
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    Thumb,
    Medium,
    High,
}
impl Tier {
    pub fn screen(side: f64) -> Self {
        if side <= 320. {
            Self::Thumb
        } else if side <= 1100. {
            Self::Medium
        } else {
            Self::High
        }
    }
}
struct GradeBase {
    high: image::RgbaImage,
    medium: Option<image::RgbaImage>,
}
type SharedBase = Arc<std::sync::OnceLock<GradeBase>>;
impl GradeBase {
    fn pixels<'a>(
        slot: &'a SharedBase,
        a: &Arc<Asset>,
        fx: &Effects,
        tier: Tier,
    ) -> Option<&'a image::RgbaImage> {
        if slot.get().is_none() {
            let high = decode_base(a, Tier::High, fx)?;
            let side = high.width().max(high.height());
            let medium = (side > 1600).then(|| {
                let dimension = |n: u32| ((n as f64 * 1600. / side as f64).round() as u32).max(1);
                image::imageops::thumbnail(&high, dimension(high.width()), dimension(high.height()))
            });
            let _ = slot.set(Self { high, medium });
        }
        let base = slot.get()?;
        Some(if tier == Tier::High {
            &base.high
        } else {
            base.medium.as_ref().unwrap_or(&base.high)
        })
    }
}
enum Job {
    Warm(Arc<Asset>, Effects, SharedBase),
    Render(String, Arc<Asset>, Tier, Effects, Option<SharedBase>),
}
#[derive(Clone)]
pub enum Media {
    Picture(Arc<RenderImage>),

    Fallback,
}
fn decode_base(a: &Arc<Asset>, large: Tier, fx: &Effects) -> Option<image::RgbaImage> {
    if a.file_type == "video" || a.file_type == "image" || a.cover_path.is_some() {
        let side = match large {
            Tier::Thumb => 480,
            Tier::Medium => 1600,
            Tier::High => 4096,
        };
        let decode = || {
            if a.file_type == "video" && a.cover_path.is_none() {
                return super::video::poster(a.clone());
            }
            let source = if a.file_type == "image" {
                &a.abs_path
            } else {
                a.cover_path.as_ref()?
            };
            let mut reader = image::ImageReader::open(source)
                .ok()?
                .with_guessed_format()
                .ok()?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(256 << 20);
            reader.limits(limits);
            reader.decode().ok()
        };
        let decoded = if large == Tier::Thumb {
            folio_core::thumbnails::thumbnail(a, decode)
        } else {
            decode()
        }?;
        let decoded = fx.geometry(decoded);
        let pixels = if decoded.width().max(decoded.height()) > side {
            decoded.thumbnail(side, side)
        } else {
            decoded
        }
        .into_rgba8();
        Some(pixels)
    } else {
        None
    }
}
#[core::prelude::v1::test]
fn canvas_drag_does_not_queue_decodes() {
    let mut decoder = Decoder::new();
    decoder.cache_only = true;
    let asset = Arc::new(local_record(
        std::path::Path::new("test.png"),
        "test.png".into(),
        "image",
        "png".into(),
        0,
    ));
    for _ in 0..20 {
        assert!(decoder.cached(&asset).is_none());
        let _ = decoder.get(&asset, false);
    }
    assert!(decoder.pending.is_empty());
    decoder.cache_only = false;
    let _ = decoder.get(&asset, false);
    assert_eq!(decoder.pending.len(), 1);
}
pub struct Decoder {
    pub(crate) scale_factor: f32,
    // During canvas gestures keep existing GPU textures, including lower tiers.
    pub(crate) cache_only: bool,
    // Only the active grading item retains ungraded pixels, initialized on the decode worker.
    base: Option<(String, SharedBase)>,
    // Keep only cache keys, never retain evicted GPU textures. Coalesce wheel motion
    // while one adjustment is in flight and present the last ready frame.
    previews: std::collections::HashMap<String, (Tier, String)>,
    live: Option<(String, String)>,
    small: Cache<Media>,
    medium: Cache<Media>,
    large: Cache<Media>,
    pending: HashSet<String>,
    queues: Vec<SyncSender<Job>>,
    results: Receiver<(String, Tier, Media)>,
}
impl Decoder {
    pub fn new() -> Self {
        let (tx, results) = mpsc::channel();
        let queues = (0..3)
            .map(|_| {
                let (jobs, rx) = mpsc::sync_channel::<Job>(16);
                let send = tx.clone();
                std::thread::spawn(move || {
                    for job in rx {
                        let (key, a, large, fx, base) = match job {
                            Job::Warm(a, geometry, slot) => {
                                GradeBase::pixels(&slot, &a, &geometry, Tier::High);
                                continue;
                            }
                            Job::Render(key, a, large, fx, base) => (key, a, large, fx, base),
                        };
                        let pixels = if let Some(slot) = base {
                            GradeBase::pixels(&slot, &a, &fx, large).cloned()
                        } else {
                            decode_base(&a, large, &fx)
                        };
                        let result = pixels
                            .map(|pixels| picture(fx.finish(pixels)))
                            .unwrap_or(Media::Fallback);
                        if send.send((key, large, result)).is_err() {
                            break;
                        }
                    }
                });
                jobs
            })
            .collect();
        Self {
            scale_factor: 1.,
            cache_only: false,
            previews: Default::default(),
            live: None,
            base: None,
            queues,
            results,
            pending: HashSet::new(),
            small: Cache::new(160),
            medium: Cache::new(40),
            large: Cache::new(16),
        }
    }
    fn cache(&mut self, tier: Tier) -> &mut Cache<Media> {
        match tier {
            Tier::Thumb => &mut self.small,
            Tier::Medium => &mut self.medium,
            Tier::High => &mut self.large,
        }
    }
    pub fn invalidate(&mut self, id: &str, cx: &mut App) {
        let prefix = format!("{id}:");
        if self
            .base
            .as_ref()
            .is_some_and(|(k, _)| k.starts_with(&prefix))
        {
            self.base = None;
        }
        self.previews.retain(|_, (_, k)| !k.starts_with(&prefix));
        if self
            .live
            .as_ref()
            .is_some_and(|(_, k)| k.starts_with(&prefix))
        {
            self.live = None
        }
        self.pending.retain(|key| !key.starts_with(&prefix));
        for cache in [&mut self.small, &mut self.medium, &mut self.large] {
            for item in cache.remove_prefix(&prefix) {
                if let Media::Picture(pic) = item {
                    cx.drop_image(pic, None);
                }
            }
        }
    }
    pub fn poll(&mut self, cx: &mut App) -> bool {
        let mut changed = false;
        while let Ok((key, large, item)) = self.results.try_recv() {
            changed = true;
            if !self.pending.remove(&key) {
                continue;
            }
            if self.live.as_ref().is_some_and(|(_, k)| k == &key) {
                let (id, _) = self.live.take().unwrap();
                if matches!(item, Media::Picture(_)) {
                    self.previews.insert(id, (large, key.clone()));
                }
            }
            if let Some(Media::Picture(image)) = self.cache(large).put(key, item) {
                cx.drop_image(image, None);
            }
        }
        changed
    }
    pub fn cached(&self, a: &Asset) -> Option<Media> {
        for (tier, cache) in [
            (Tier::Thumb, &self.small),
            (Tier::High, &self.large),
            (Tier::Medium, &self.medium),
        ] {
            if let Some(pic @ Media::Picture(_)) =
                cache.peek(&Self::key(a, tier, &Effects::default()))
            {
                return Some(pic.clone());
            }
        }
        None
    }
    pub fn get(&mut self, a: &Arc<Asset>, large: bool) -> Option<Media> {
        self.effects(
            a,
            if large { Tier::High } else { Tier::Thumb },
            Effects::default(),
        )
    }
    pub fn clear_grade_base(&mut self) {
        self.base = None;
    }
    pub fn board_effects(
        &mut self,
        id: &str,
        active: bool,
        drag: bool,
        a: &Arc<Asset>,
        tier: Tier,
        fx: Effects,
    ) -> Option<Media> {
        let target = if drag {
            Tier::Medium
        } else if active {
            Tier::High
        } else {
            tier
        };
        let base = if active && !self.cache_only {
            let geometry = Effects {
                flip_x: fx.flip_x,
                flip_y: fx.flip_y,
                crop: fx.crop.clone(),
                ..Default::default()
            };
            let key = Self::key(a, Tier::High, &geometry);
            if self.base.as_ref().is_none_or(|(k, _)| k != &key) {
                let slot = SharedBase::default();
                // Warm the geometry cache even when a finished high-tier texture already exists.
                if self.queues[2]
                    .try_send(Job::Warm(a.clone(), geometry, slot.clone()))
                    .is_ok()
                {
                    self.base = Some((key, slot));
                } else {
                    return self
                        .previews
                        .get(id)
                        .cloned()
                        .and_then(|(t, k)| self.cache(t).get(&k).cloned());
                }
            }
            self.base.as_ref().map(|(_, slot)| slot.clone())
        } else {
            None
        };
        if !drag || self.live.is_none() {
            let key = Self::key(a, target, &fx);
            let result = self.request(a, target, fx, base);
            if self.previews.len() > 512 {
                self.previews.clear()
            }
            if matches!(result, Some(Media::Picture(_))) {
                if self.cache(target).get(&key).is_some() {
                    self.previews.insert(id.into(), (target, key));
                }
                return result;
            }
            if drag && self.pending.contains(&key) {
                self.live = Some((id.into(), key))
            }
        }
        let (t, k) = self.previews.get(id)?.clone();
        self.cache(t).get(&k).cloned()
    }
    fn key(a: &Asset, large: Tier, fx: &Effects) -> String {
        format!(
            "{}:{}:{}:{large:?}:{fx:?}:{:?}:{}",
            a.id,
            a.modified_at,
            a.size_bytes,
            a.cover_path,
            if a.file_type == "video" {
                crate::video::codecs::generation()
            } else {
                0
            }
        )
    }
    pub fn effects(&mut self, a: &Arc<Asset>, large: Tier, fx: Effects) -> Option<Media> {
        self.request(a, large, fx, None)
    }
    fn request(
        &mut self,
        a: &Arc<Asset>,
        large: Tier,
        fx: Effects,
        base: Option<SharedBase>,
    ) -> Option<Media> {
        if large == Tier::Thumb
            && a.file_type != "image"
            && a.file_type != "video"
            && a.cover_path.is_none()
        {
            return Some(Media::Fallback);
        }
        let key_for = |large| Self::key(a, large, &fx);
        let key = key_for(large);
        let exact = self.cache(large).get(&key).cloned();
        if matches!(exact, Some(Media::Picture(_))) {
            return exact;
        }
        if !self.cache_only && exact.is_none() && !self.pending.contains(&key) {
            let workers = if large != Tier::Thumb {
                &self.queues[2..]
            } else {
                &self.queues[..2]
            };
            for q in workers {
                if q.try_send(Job::Render(
                    key.clone(),
                    a.clone(),
                    large,
                    fx.clone(),
                    base.clone(),
                ))
                .is_ok()
                {
                    self.pending.insert(key);
                    break;
                }
            }
        }
        for tier in [Tier::High, Tier::Medium, Tier::Thumb] {
            if tier != large
                && !(base.is_some() && tier == Tier::Thumb)
                && let Some(pic @ Media::Picture(_)) = self.cache(tier).get(&key_for(tier))
            {
                return Some(pic.clone());
            }
        }
        exact
    }
}
#[core::prelude::v1::test]
fn grading_cache_stays_sharp() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("4k.png");
    image::RgbaImage::from_pixel(5000, 100, image::Rgba([30, 40, 50, 255]))
        .save(&path)
        .unwrap();
    let asset = Arc::new(local_asset(&path, "4k.png".into()).unwrap());
    let mut decoder = Decoder::new();
    let mut fx = Effects::default();
    decoder.board_effects("photo", true, true, &asset, Tier::High, fx.clone());
    let (_, tier, _) = decoder
        .results
        .recv_timeout(std::time::Duration::from_secs(10))
        .unwrap();
    assert_eq!(tier, Tier::Medium);
    let slot = &decoder.base.as_ref().unwrap().1;
    std::fs::remove_file(path).unwrap();
    fx.grade = Some(r#"{"exposure":1}"#.into());
    let pixels = GradeBase::pixels(slot, &asset, &fx, tier).unwrap();
    assert_eq!(pixels.width(), 1600);
    assert_eq!(fx.finish(pixels.clone())[(0, 0)][0], 60);
    assert_eq!(
        GradeBase::pixels(slot, &asset, &fx, Tier::High)
            .unwrap()
            .width(),
        4096
    );
}
#[core::prelude::v1::test]
fn physical_tiers() {
    assert_eq!(Tier::screen(320.), Tier::Thumb);
    assert_eq!(Tier::screen(1100.), Tier::Medium);
    assert_eq!(Tier::screen(1101.), Tier::High);
}

#[core::prelude::v1::test]
fn vertical_geometry() {
    let src = image::RgbaImage::from_fn(2, 3, |x, y| image::Rgba([x as u8, y as u8, 0, 255]));
    let fx = Effects {
        flip_y: true,
        ..Default::default()
    };
    let result = fx.geometry(src.clone().into()).into_rgba8();
    assert_eq!(result, image::imageops::flip_vertical(&src));
}
#[core::prelude::v1::test]
fn full_resolution_copy() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("original.png");
    let input = image::RgbaImage::from_fn(6400, 3, |x, y| {
        image::Rgba([(x % 100) as u8, 20, 40, 142 + y as u8])
    });
    input.save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let mut fx = Effects {
        flip_x: true,
        flip_y: true,
        turns: 0,
        grayscale: false,
        crop: Some(r#"{"x":0.5,"y":0,"w":0.5,"h":1}"#.into()),
        grade: Some(r#"{"exposure":1}"#.into()),
    };
    let out = fx.original(path.to_str().unwrap()).unwrap();
    assert_eq!(out.dimensions(), (3200, 3));
    assert_eq!(out.get_pixel(0, 0).0, [198, 40, 80, 144]);
    assert_eq!(out.get_pixel(3199, 2).0, [0, 40, 80, 142]);
    fx.grayscale = true;
    let gray = fx.original(path.to_str().unwrap()).unwrap();
    assert_eq!(gray.get_pixel(0, 0).0, [76, 76, 76, 144]);
    let pane = crate::viewer::Pane::new((3200., 3.), (0.5, 0.5), false, 1.);
    let pos = pane.pixel((0., 0.), 1., out.dimensions()).unwrap();
    assert_eq!(crate::viewer::hex(out[pos].0), "#C62850");
    assert_eq!(crate::viewer::hex(gray[pos].0), "#4C4C4C");
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

// Temporary media shares the decoder and player, never the vault index.
pub(crate) fn local_asset(path: &std::path::Path, name: String) -> anyhow::Result<Asset> {
    let ext = path
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default();
    let (kind, format) = folio_core::scanner::classify_extension(ext);
    anyhow::ensure!(matches!(kind, "image" | "video"), "仅支持图片和视频");
    let mut a = local_record(path, name, kind, format, path.metadata()?.len());
    if kind == "video" {
        let v = folio_core::video_meta::inspect(path, &a.format);
        a.width = v.width;
        a.height = v.height;
        a.duration_sec = v.duration;
        a.fps = v.fps;
        a.codec = v.codec;
    } else {
        let (w, h) = image::ImageReader::open(path)?
            .with_guessed_format()?
            .into_dimensions()?;
        a.width = Some(w);
        a.height = Some(h);
    }
    Ok(a)
}
pub(crate) fn cache_child(name: &str) -> Option<std::path::PathBuf> {
    Some(
        folio_core::thumbnails::cache_directory()?
            .parent()?
            .join(name),
    )
}

pub(crate) fn local_record(
    path: &std::path::Path,
    name: String,
    kind: &str,
    format: String,
    bytes: u64,
) -> Asset {
    Asset {
        id: path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        name,
        relative_path: String::new(),
        abs_path: path.to_string_lossy().into_owned(),
        folder_id: String::new(),
        file_type: kind.into(),
        format,
        size_bytes: bytes,
        width: None,
        height: None,
        duration_sec: None,
        fps: None,
        codec: None,
        rating: 0,
        pinned: false,
        tags: vec![],
        note: String::new(),
        source_url: None,
        palette: vec![],
        cover_path: None,
        drive_file_id: None,
        sync_status: String::new(),
        created_at: String::new(),
        modified_at: String::new(),
    }
}
