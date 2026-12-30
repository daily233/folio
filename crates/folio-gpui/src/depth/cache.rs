//! Distinct budgets for stills, the current precise video frame and playback.
//! Only the still cache keeps a colour preview. Playback always composites
//! against the decoder's current frame.
use super::{DepthField, RgbaImage, unit};
use folio_core::models::Asset;
use std::{
    collections::{HashSet, VecDeque},
    sync::{Arc, LazyLock, Mutex},
};

#[derive(Default)]
pub(crate) struct Purge {
    pub ids: HashSet<String>,
    pub paths: HashSet<String>,
    pub all: bool,
}
impl Purge {
    pub fn add(&mut self, a: &Asset) {
        self.ids.insert(a.id.clone());
        self.paths.insert(a.abs_path.clone());
    }
    pub fn matches(&self, a: &Asset) -> bool {
        self.all || self.ids.contains(&a.id) || self.paths.contains(&a.abs_path)
    }
}
struct Compact {
    preview: (u32, u32),
    width: u32,
    height: u32,
    values: Vec<u16>,
}
impl Compact {
    fn pack(field: &DepthField, preview: (u32, u32)) -> Self {
        Self {
            preview,
            width: field.width,
            height: field.height,
            values: field
                .values
                .iter()
                .map(|&d| (unit(d) * 65535.).round() as u16)
                .collect(),
        }
    }
    fn expand(&self) -> DepthField {
        DepthField {
            width: self.width,
            height: self.height,
            values: self.values.iter().map(|&v| v as f32 / 65535.).collect(),
        }
    }
}

struct Entry<T> {
    asset: Arc<Asset>,
    stream: String,
    index: Option<i64>,
    value: Arc<T>,
}
struct Lru<T, const N: usize>(VecDeque<Entry<T>>);
impl<T, const N: usize> Default for Lru<T, N> {
    fn default() -> Self {
        Self(VecDeque::new())
    }
}
impl<T, const N: usize> Lru<T, N> {
    fn get(&mut self, stream: &str, index: Option<i64>) -> Option<Arc<T>> {
        let n = self
            .0
            .iter()
            .position(|v| v.index == index && v.stream == stream)?;
        let entry = self.0.remove(n)?;
        let result = entry.value.clone();
        self.0.push_back(entry);
        Some(result)
    }
    fn put(&mut self, asset: Arc<Asset>, stream: String, index: Option<i64>, value: Arc<T>) {
        self.0.retain(|v| v.index != index || v.stream != stream);
        if self.0.len() >= N {
            self.0.pop_front();
        }
        self.0.push_back(Entry {
            asset,
            stream,
            index,
            value,
        });
    }
    fn purge(&mut self, p: &Purge) {
        self.0.retain(|v| !p.matches(&v.asset));
    }
}
type Still = (Arc<DepthField>, Arc<RgbaImage>);
#[derive(Default)]
struct Maps {
    photos: Lru<Still, 32>,
    precise: Lru<DepthField, 1>,
    live: Lru<Compact, 360>,
    generation: u64,
}
impl Maps {
    fn purge(&mut self, p: &Purge) {
        self.generation += 1;
        self.photos.purge(p);
        self.precise.purge(p);
        self.live.purge(p);
    }
    fn segments(&self, stream: &str, frames: f64) -> Vec<(f32, f32)> {
        if frames <= 0. || !frames.is_finite() {
            return vec![];
        }
        let mut indices: Vec<_> = self
            .live
            .0
            .iter()
            .filter(|v| v.stream == stream)
            .filter_map(|v| v.index)
            .collect();
        indices.sort_unstable();
        let mut ranges: Vec<(i64, i64)> = vec![];
        for i in indices {
            if let Some(last) = ranges.last_mut()
                && last.1 == i
            {
                last.1 += 1
            } else {
                ranges.push((i, i + 1))
            }
        }
        let fraction = |n: i64| (n as f64 / frames).clamp(0., 1.) as f32;
        ranges
            .into_iter()
            .map(|(a, b)| (fraction(a), fraction(b)))
            .collect()
    }
}
static MAPS: LazyLock<Mutex<Maps>> = LazyLock::new(Default::default);
pub(super) fn purge(p: &Purge) {
    MAPS.lock().unwrap().purge(p);
}
pub(super) fn segments(stream: &str, frames: f64) -> Vec<(f32, f32)> {
    MAPS.lock().unwrap().segments(stream, frames)
}
pub(super) fn generation() -> u64 {
    MAPS.lock().unwrap().generation
}

pub(super) fn still(key: &str) -> Option<Arc<Still>> {
    MAPS.lock().unwrap().photos.get(key, None)
}
pub(super) fn save_still(generation: u64, a: &Arc<Asset>, key: String, v: Still) {
    let mut maps = MAPS.lock().unwrap();
    if maps.generation == generation {
        maps.photos.put(a.clone(), key, None, Arc::new(v));
    }
}
pub(super) fn has_live_frame(stream: &str, index: Option<i64>) -> bool {
    MAPS.lock().unwrap().live.get(stream, index).is_some()
}
pub(super) fn live_frame(
    stream: &str,
    index: Option<i64>,
) -> Option<(Arc<DepthField>, (u32, u32))> {
    let compact = MAPS.lock().unwrap().live.get(stream, index)?;
    Some((Arc::new(compact.expand()), compact.preview))
}
pub(super) fn precise_frame(stream: &str, index: Option<i64>) -> Option<Arc<DepthField>> {
    MAPS.lock().unwrap().precise.get(stream, index)
}
pub(super) fn save_frame(
    generation: u64,
    a: &Arc<Asset>,
    stream: String,
    index: Option<i64>,
    preview: Option<(u32, u32)>,
    map: Arc<DepthField>,
) {
    let packed = preview.map(|size| Arc::new(Compact::pack(&map, size)));
    let mut maps = MAPS.lock().unwrap();
    if maps.generation != generation {
        return;
    }
    if let Some(v) = packed {
        maps.live.put(a.clone(), stream, index, v);
    } else {
        maps.precise.put(a.clone(), stream, index, map);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::depth::disk;
    fn asset(name: &str) -> Arc<Asset> {
        Arc::new(crate::media::local_record(
            std::path::Path::new(name),
            name.into(),
            "video",
            "MOV".into(),
            0,
        ))
    }
    fn field() -> DepthField {
        DepthField {
            width: 2,
            height: 2,
            values: vec![0., 0.123456, 0.994, 1.],
        }
    }
    #[test]
    fn rolling_planes_and_segments() {
        let mut m = Maps::default();
        let a = asset("a.mov");
        for n in 0..360 {
            m.live.put(
                a.clone(),
                "clip".into(),
                Some(n),
                Arc::new(Compact::pack(&field(), (2, 2))),
            );
        }
        assert_eq!(m.segments("clip", 720.), [(0., 0.5)]);
        let decoded = m.live.get("clip", Some(0)).unwrap().expand();
        for (v, w) in decoded.values.iter().zip(field().values) {
            assert!((v - w).abs() < 1e-4);
        }
        m.live.put(
            a,
            "clip".into(),
            Some(360),
            Arc::new(Compact::pack(&field(), (2, 2))),
        );
        assert_eq!(m.live.0.len(), 360);
        assert!(m.live.get("clip", Some(1)).is_none());
        assert_eq!(m.segments("clip", 720.).len(), 2);
    }
    #[test]
    fn selective_removal_preserves_other_assets() {
        let d = tempfile::tempdir().unwrap();
        let mut maps = Maps::default();
        let (a, b) = (asset("a.mov"), asset("b.mov"));
        for v in [&a, &b] {
            maps.live.put(
                v.clone(),
                v.id.clone(),
                Some(1),
                Arc::new(Compact::pack(&field(), (2, 2))),
            );
            maps.photos.put(
                v.clone(),
                v.id.clone(),
                None,
                Arc::new((Arc::new(field()), Arc::new(RgbaImage::new(2, 2)))),
            );
            disk::write(d.path(), v, "poster", &field(), generation()).unwrap();
        }
        maps.precise
            .put(a.clone(), a.id.clone(), Some(1), Arc::new(field()));
        let mut p = Purge::default();
        p.paths.insert(a.abs_path.clone());
        maps.purge(&p);
        disk::purge(d.path(), &p).unwrap();
        assert!(maps.precise.0.is_empty());
        for v in [&a, &b] {
            let kept = v.id == b.id;
            assert_eq!(maps.live.get(&v.id, Some(1)).is_some(), kept);
            assert_eq!(maps.photos.get(&v.id, None).is_some(), kept);
            assert_eq!(
                disk::read(d.path(), v, "poster", generation()).is_ok(),
                kept
            );
        }
        p.ids.insert(b.id.clone());
        disk::purge(d.path(), &p).unwrap();
        assert_eq!(d.path().read_dir().unwrap().count(), 0);
    }
}
