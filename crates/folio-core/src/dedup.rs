use crate::models::Asset;
use rayon::prelude::*;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    Arc,
};

pub fn dhash(image: &image::DynamicImage) -> u64 {
    let gray = image
        .resize_exact(9, 8, image::imageops::FilterType::Triangle)
        .to_luma8();
    gray.as_raw()
        .chunks_exact(9)
        .flat_map(|row| row.windows(2))
        .fold(0, |hash, pair| (hash << 1) | u64::from(pair[0] > pair[1]))
}
pub fn distance(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

pub type Fingerprints = Vec<(Arc<Asset>, u64)>;
pub fn scan(
    items: &[Arc<Asset>],
    cancel: &AtomicBool,
    progress: &AtomicUsize,
) -> Result<Fingerprints, String> {
    crate::pool().map(|pool| {
        pool.install(|| {
            items
                .par_iter()
                .filter_map(|a| {
                    if cancel.load(Relaxed) || a.file_type != "image" {
                        return None;
                    }
                    let img = crate::thumbnails::thumbnail(a, || {
                        image::ImageReader::open(&a.abs_path)
                            .ok()?
                            .with_guessed_format()
                            .ok()?
                            .decode()
                            .ok()
                    });
                    let result = img.map(|img| (a.clone(), dhash(&img)));
                    progress.fetch_add(1, Relaxed);
                    result
                })
                .collect()
        })
    })
}

// Index only group leaders. Every suggested removal must match its keeper directly.
pub fn groups(mut items: Fingerprints, limit: u32, cancel: &AtomicBool) -> Vec<Vec<Arc<Asset>>> {
    let limit = limit.min(64);
    items.sort_by_key(|(a, _)| {
        std::cmp::Reverse(
            u128::from(a.width.unwrap_or(0))
                * u128::from(a.height.unwrap_or(0))
                * u128::from(a.size_bytes),
        )
    });
    let mut tree: Vec<(u64, std::collections::BTreeMap<u32, usize>)> = vec![];
    let mut groups: Vec<Vec<Arc<Asset>>> = vec![];
    for (a, hash) in items {
        if cancel.load(Relaxed) {
            return vec![];
        }
        let mut stack = vec![];
        if !tree.is_empty() {
            stack.push(0usize)
        }
        let mut found = None;
        while let Some(j) = stack.pop() {
            let (leader, edges) = &tree[j];
            let d = distance(*leader, hash);
            if d <= limit {
                found = Some(j);
                break;
            }
            stack.extend(
                edges
                    .range(d.saturating_sub(limit)..=d.saturating_add(limit))
                    .map(|(_, v)| *v),
            );
        }
        if let Some(j) = found {
            groups[j].push(a);
            continue;
        }
        let index = tree.len();
        if index > 0 {
            let mut j = 0;
            loop {
                let d = distance(tree[j].0, hash);
                if let Some(next) = tree[j].1.get(&d) {
                    j = *next
                } else {
                    tree[j].1.insert(d, index);
                    break;
                }
            }
        }
        tree.push((hash, Default::default()));
        groups.push(vec![a]);
    }
    groups.retain(|g| g.len() > 1);
    groups
}

#[test]
fn gradients_and_compression() {
    let gradient = |reverse: bool| {
        image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(180, 160, |x, _| {
            image::Rgb([if reverse { 200 - x as u8 } else { x as u8 }; 3])
        }))
    };
    let a = gradient(false);
    let h = dhash(&a);
    assert_eq!(distance(h, dhash(&a)), 0);
    let mut jpeg = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85)
        .encode_image(&a.thumbnail(164, 144))
        .unwrap();
    assert!(distance(h, dhash(&image::load_from_memory(&jpeg).unwrap())) <= 2);
    assert_eq!(distance(h, dhash(&gradient(true))), 64);
}

#[test]
fn best_copy_is_leader() {
    let asset = |id: &str, w: u32, size: u64| {
        Arc::new(serde_json::from_value::<Asset>(serde_json::json!({
 "id":id,"width":w,"height":100,"sizeBytes":size,"name":id,"relativePath":"","absPath":"","folderId":"","fileType":"image","format":"png","rating":0,"pinned":false,"tags":[],"note":"","palette":[],"syncStatus":"","modifiedAt":""
 })).unwrap())
    };
    let items = vec![
        (asset("small", 30, 2), 3),
        (asset("best", 100, 4), 0),
        (asset("other", 10, 1), 63),
    ];
    for (threshold, count) in [(2, 2), (6, 3), (10, 3)] {
        let g = groups(items.clone(), threshold, &AtomicBool::new(false));
        assert_eq!(g[0][0].id, "best");
        assert_eq!(g[0].len(), count);
    }
}
