use super::{command, find_ffprobe};
use std::{
    collections::HashMap,
    path::Path,
    sync::{LazyLock, Mutex},
    time::SystemTime,
};

#[derive(Clone, Debug)]
pub(crate) struct Info {
    pub width: u32,
    pub height: u32,
    pub rate: Option<String>,
    pub duration: Option<f64>,
    pub rotated: bool,
    pub alpha: bool,
}
impl Info {
    pub fn fps(&self) -> Option<f64> {
        parse_rate(self.rate.as_deref()?)
    }
    pub fn dimensions(&self, live: bool) -> (u32, u32) {
        let (w, h) = if self.rotated {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        };
        if !live || w.max(h) <= 1920 {
            return (w, h);
        }
        let scale = 1920. / f64::from(w.max(h));
        let side = |n: u32| (f64::from(n) * scale).round().max(1.) as u32;
        (side(w), side(h))
    }
}
pub(super) fn parse_rate(s: &str) -> Option<f64> {
    let (a, b) = s.split_once('/').unwrap_or((s, "1"));
    let n = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
    (n.is_finite() && n > 0. && n <= 1000.).then_some(n)
}
type Entries = HashMap<String, (SystemTime, u64, Info)>;
#[derive(Default)]
struct Metadata {
    entries: Entries,
    generation: u64,
}
static CACHE: LazyLock<Mutex<Metadata>> = LazyLock::new(Default::default);
pub(crate) fn purge_probe(p: &crate::depth::Purge) {
    let mut c = CACHE.lock().unwrap();
    c.generation += 1;
    c.entries
        .retain(|path, _| !p.all && !p.paths.contains(path));
}

// Only called from media workers. Do not hold the lock while running FFprobe.
pub(crate) fn probe(path: &str) -> Option<Info> {
    let (modified, size) = if super::streaming(path) {
        // Each preview owns a unique URL for its entire lifetime.
        (SystemTime::UNIX_EPOCH, 0)
    } else {
        let meta = Path::new(path).metadata().ok()?;
        (meta.modified().ok()?, meta.len())
    };
    let cache = CACHE.lock().unwrap();
    let generation = cache.generation;
    if let Some((stamp, len, info)) = cache.entries.get(path)
        && *stamp == modified
        && *len == size
    {
        return Some(info.clone());
    }
    drop(cache);
    let entries = concat!(
        "stream=width,height,avg_frame_rate,pix_fmt,duration:",
        "stream_side_data=rotation:format=duration"
    );
    let mut cmd = command(&find_ffprobe()?);
    super::input_options(&mut cmd, path);
    let output = cmd
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            entries,
            "-of",
            "json",
            "-i",
            path,
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let data: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let s = data["streams"].get(0)?;
    let pix = s["pix_fmt"].as_str().unwrap_or_default();
    let info = Info {
        width: s["width"].as_u64()?.try_into().ok()?,
        height: s["height"].as_u64()?.try_into().ok()?,
        rate: s["avg_frame_rate"]
            .as_str()
            .filter(|r| parse_rate(r).is_some())
            .map(str::to_owned),
        duration: [&data["format"]["duration"], &s["duration"]]
            .into_iter()
            .find_map(|d| {
                d.as_str()?
                    .parse::<f64>()
                    .ok()
                    .filter(|d| d.is_finite() && *d > 0.)
            }),
        rotated: s["side_data_list"].as_array().is_some_and(|list| {
            list.iter().any(|v| {
                v["rotation"]
                    .as_i64()
                    .is_some_and(|r| r.rem_euclid(180) == 90)
            })
        }),
        alpha: [
            "rgba", "bgra", "argb", "abgr", "yuva", "gbrap", "ya", "ayuv",
        ]
        .iter()
        .any(|prefix| pix.starts_with(prefix)),
    };
    if !(1..=40_000_000).contains(&(u64::from(info.width) * u64::from(info.height))) {
        return None;
    }
    let mut cache = CACHE.lock().unwrap();
    if cache.generation != generation {
        return Some(info);
    }
    let cache = &mut cache.entries;
    if cache.len() >= 256 {
        cache.clear();
    }
    cache.insert(path.into(), (modified, size, info.clone()));
    Some(info)
}
