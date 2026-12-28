use folio_core::models::Asset;
use folio_gpui::Cache;
use gpui::*;
use std::{
    collections::HashSet,
    io::Read,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender},
    },
};

type Job = (String, Arc<Asset>, bool);
#[derive(Clone)]
pub enum Media {
    Picture(Arc<RenderImage>),
    Text(String),
    Fallback,
}
fn load(a: &Asset, large: bool) -> Option<Media> {
    if a.file_type == "image" {
        let side = if large { 2048 } else { 300 };
        let mut reader = image::ImageReader::open(&a.abs_path)
            .ok()?
            .with_guessed_format()
            .ok()?;
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(256 << 20);
        reader.limits(limits);
        let decoded = reader.decode().ok()?;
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
    } else if large
        && matches!(
            a.format.as_str(),
            "TXT" | "MD" | "JSON" | "CSV" | "LOG" | "TOML" | "XML" | "YAML" | "YML" | "INI"
        )
    {
        let mut buf = Vec::new();
        std::fs::File::open(&a.abs_path)
            .ok()?
            .take(128 * 1024)
            .read_to_end(&mut buf)
            .ok()?;
        Some(Media::Text(String::from_utf8_lossy(&buf).into_owned()))
    } else {
        None
    }
}
pub struct Decoder {
    small: Cache<Media>,
    large: Cache<Media>,
    pending: HashSet<String>,
    queues: Vec<SyncSender<Job>>,
    results: Receiver<(String, bool, Media)>,
}
impl Decoder {
    pub fn new() -> Self {
        let (tx, results) = mpsc::channel();
        let queues = (0..3)
            .map(|_| {
                let (jobs, rx) = mpsc::sync_channel::<Job>(16);
                let send = tx.clone();
                std::thread::spawn(move || {
                    for (key, a, large) in rx {
                        let result = load(&a, large).unwrap_or(Media::Fallback);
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
            small: Cache::new(128),
            large: Cache::new(2),
        }
    }
    fn cache(&mut self, large: bool) -> &mut Cache<Media> {
        if large {
            &mut self.large
        } else {
            &mut self.small
        }
    }
    pub fn poll(&mut self, cx: &mut App) -> bool {
        let mut changed = false;
        while let Ok((key, large, item)) = self.results.try_recv() {
            changed = true;
            self.pending.remove(&key);
            if let Some(Media::Picture(image)) = self.cache(large).put(key, item) {
                cx.drop_image(image, None);
            }
        }
        changed
    }
    pub fn get(&mut self, a: &Arc<Asset>, large: bool) -> Option<Media> {
        if !large && a.file_type != "image" {
            return Some(Media::Fallback);
        }
        let key = format!("{}:{}:{}:{large}", a.id, a.modified_at, a.size_bytes);
        if let Some(m) = self.cache(large).get(&key) {
            return Some(m.clone());
        }
        if !self.pending.contains(&key) {
            let workers = if large {
                &self.queues[2..]
            } else {
                &self.queues[..2]
            };
            for q in workers {
                if q.try_send((key.clone(), a.clone(), large)).is_ok() {
                    self.pending.insert(key);
                    break;
                }
            }
        }
        None
    }
}
