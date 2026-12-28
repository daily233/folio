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

#[derive(Default, Debug)]
pub struct Effects(pub bool, pub bool, pub Option<String>);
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
        let mut decoded = if large == Tier::Thumb || a.file_type == "video" {
            folio_core::thumbnails::thumbnail(a, decode)
        } else {
            decode()
        }?;
        if let Some(json) = fx.2 {
            let [x, y, w, h] = super::board::crop(&json);
            let (a, b) = (decoded.width() as f64, decoded.height() as f64);
            decoded = decoded.crop_imm(
                (a * x) as u32,
                (b * y) as u32,
                ((a * w) as u32).max(1),
                ((b * h) as u32).max(1),
            );
        }
        if fx.0 {
            decoded = decoded.fliph();
        }
        if fx.1 {
            decoded = decoded.grayscale();
        }
        let mut pixels = if decoded.width().max(decoded.height()) > side {
            decoded.thumbnail(side, side)
        } else {
            decoded
        }
        .into_rgba8();
        for pixel in pixels.pixels_mut() {
            pixel.0.swap(0, 2);
        }
        Some(Media::Picture(Arc::new(RenderImage::new(vec![
            image::Frame::new(pixels),
        ]))))
    } else {
        None
    }
}
pub struct Decoder {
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
    pub fn effects(&mut self, a: &Arc<Asset>, large: Tier, fx: Effects) -> Option<Media> {
        if large == Tier::Thumb
            && a.file_type != "image"
            && a.file_type != "video"
            && a.cover_path.is_none()
        {
            return Some(Media::Fallback);
        }
        let key_for = |large: Tier| {
            format!(
                "{}:{}:{}:{large:?}:{fx:?}:{:?}",
                a.id, a.modified_at, a.size_bytes, a.cover_path
            )
        };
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
                if q.try_send((
                    key.clone(),
                    a.clone(),
                    large,
                    Effects(fx.0, fx.1, fx.2.clone()),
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
