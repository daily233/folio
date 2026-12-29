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
pub struct Effects(pub bool, pub bool, pub Option<String>, pub Option<String>);
impl Effects {
    pub fn from_item(item: &folio_core::models::BoardItem, global: bool) -> Self {
        Self(
            item.flip_x,
            item.grayscale || global,
            item.crop_json.clone(),
            item.grade_json.clone(),
        )
    }
    pub(crate) fn geometry(&self, mut decoded: image::DynamicImage) -> image::DynamicImage {
        if let Some(json) = &self.2 {
            let [x, y, w, h] = super::board::crop(json);
            let (a, b) = (decoded.width(), decoded.height());
            let left = ((a as f64 * x) as u32).min(a.saturating_sub(1));
            let top = ((b as f64 * y) as u32).min(b.saturating_sub(1));
            decoded = decoded.crop_imm(
                left,
                top,
                ((a as f64 * w) as u32).max(1).min(a - left),
                ((b as f64 * h) as u32).max(1).min(b - top),
            );
        }
        if self.0 { decoded.fliph() } else { decoded }
    }
    pub(crate) fn finish(&self, mut pixels: image::RgbaImage) -> image::RgbaImage {
        super::grade::Grade::parse(self.3.as_deref()).apply(&mut pixels, self.1);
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
type Job = (String, Arc<Asset>, Tier, Effects);
#[derive(Clone)]
pub enum Media {
    Picture(Arc<RenderImage>),

    Fallback,
}
fn load(a: &Arc<Asset>, large: Tier, fx: Effects) -> Option<Media> {
    if a.file_type == "video" || a.file_type == "image" || a.cover_path.is_some() {
        let side = match large {
            Tier::Thumb => 480,
            Tier::Medium => 1280,
            Tier::High => 3072,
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
        let decoded = if large == Tier::Thumb || a.file_type == "video" {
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
        Some(picture(fx.finish(pixels)))
    } else {
        None
    }
}
pub struct Decoder {
    // Keep only cache keys, never retain evicted GPU textures. Coalesce wheel motion
    // while one thumbnail is in flight and present the last ready frame.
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
                    for (key, a, large, fx) in rx {
                        let result = load(&a, large, fx).unwrap_or(Media::Fallback);
                        if send.send((key, large, result)).is_err() {
                            break;
                        }
                    }
                });
                jobs
            })
            .collect();
        Self {
            previews: Default::default(),
            live: None,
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
    pub fn get(&mut self, a: &Arc<Asset>, large: bool) -> Option<Media> {
        self.effects(
            a,
            if large { Tier::High } else { Tier::Thumb },
            Effects::default(),
        )
    }
    pub fn board_effects(
        &mut self,
        id: &str,
        drag: bool,
        a: &Arc<Asset>,
        tier: Tier,
        fx: Effects,
    ) -> Option<Media> {
        let target = if drag { Tier::Thumb } else { tier };
        if !drag || self.live.is_none() {
            let key = Self::key(a, target, &fx);
            let result = self.effects(a, target, fx);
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
            "{}:{}:{}:{large:?}:{fx:?}:{:?}",
            a.id, a.modified_at, a.size_bytes, a.cover_path
        )
    }
    pub fn effects(&mut self, a: &Arc<Asset>, large: Tier, fx: Effects) -> Option<Media> {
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
        if exact.is_none() && !self.pending.contains(&key) {
            let workers = if large != Tier::Thumb {
                &self.queues[2..]
            } else {
                &self.queues[..2]
            };
            for q in workers {
                if q.try_send((key.clone(), a.clone(), large, fx.clone()))
                    .is_ok()
                {
                    self.pending.insert(key);
                    break;
                }
            }
        }
        for tier in [Tier::High, Tier::Medium, Tier::Thumb] {
            if tier != large
                && let Some(pic @ Media::Picture(_)) = self.cache(tier).get(&key_for(tier))
            {
                return Some(pic.clone());
            }
        }
        exact
    }
}
#[core::prelude::v1::test]
fn physical_tiers() {
    assert_eq!(Tier::screen(320.), Tier::Thumb);
    assert_eq!(Tier::screen(1100.), Tier::Medium);
    assert_eq!(Tier::screen(1101.), Tier::High);
}

#[core::prelude::v1::test]
fn full_resolution_copy() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("original.png");
    let input =
        image::RgbaImage::from_fn(6400, 3, |x, _| image::Rgba([(x % 100) as u8, 20, 40, 142]));
    input.save(&path).unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let mut fx = Effects(
        true,
        false,
        Some(r#"{"x":0.5,"y":0,"w":0.5,"h":1}"#.into()),
        Some(r#"{"exposure":1}"#.into()),
    );
    let out = fx.original(path.to_str().unwrap()).unwrap();
    assert_eq!(out.dimensions(), (3200, 3));
    assert_eq!(out.get_pixel(0, 0).0, [198, 40, 80, 142]);
    assert_eq!(out.get_pixel(3199, 2).0, [0, 40, 80, 142]);
    fx.1 = true;
    let gray = fx.original(path.to_str().unwrap()).unwrap();
    assert_eq!(gray.get_pixel(0, 0).0, [76, 76, 76, 142]);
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
