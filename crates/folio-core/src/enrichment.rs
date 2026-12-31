use crate::{
    db::{Cleanup, Database},
    import::ImportProgress,
    models::Asset,
};
use rayon::prelude::*;
use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};

/// Resume only interrupted work. Unsupported formats are not retried on every scan.
pub fn pending<C: Cleanup>(db: &Database<C>, assets: &[Asset]) -> Result<Vec<Asset>, String> {
    let mut stmt = db
        .conn
        .prepare("SELECT asset_id FROM pending_metadata")
        .map_err(|e| e.to_string())?;
    let ids = stmt
        .query_map([], |r| r.get::<_, String>(0))
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<std::collections::HashSet<_>>>()
        .map_err(|e| e.to_string())?;
    Ok(assets
        .iter()
        .filter(|a| ids.contains(&a.id))
        .cloned()
        .collect())
}

pub fn enrich<C: Cleanup>(
    db: &Database<C>,
    jobs: &mut [Asset],
    report: impl Fn(ImportProgress),
) -> Result<(), String> {
    if jobs.is_empty() {
        return Ok(());
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(3)
        .build()
        .map_err(|e| e.to_string())?;
    let total = jobs.len();
    let mut done = 0;
    let mut last = Instant::now();
    report(ImportProgress {
        done,
        total,
        phase: "enrichment",
        current_name: String::new(),
    });
    for batch in jobs.chunks_mut(48) {
        pool.install(|| {
            batch.par_iter_mut().for_each(|a| {
                let path = Path::new(&a.abs_path);
                if a.file_type == "image" && a.palette.is_empty() {
                    a.palette = extract_palette(path)
                } else if a.file_type == "video" {
                    let video = crate::video_meta::inspect(path, &a.format);
                    a.width = video.width;
                    a.height = video.height;
                    a.duration_sec = video.duration;
                    a.fps = video.fps;
                    a.codec = video.codec;
                }
            })
        });
        db.batch(|| {
            let mut stmt = db
                .conn
                .prepare(
                    "UPDATE assets SET palette_json=CASE WHEN palette_json='[]' THEN ? ELSE palette_json END, width=coalesce(?,width),
                 height=coalesce(?,height), duration_sec=?, fps=?, codec=?
                 WHERE id=? AND size_bytes=? AND modified_at=? AND abs_path=?",
                )
                .map_err(|e| e.to_string())?;
            let mut finish = db
                .conn
                .prepare("DELETE FROM pending_metadata WHERE asset_id=?")
                .map_err(|e| e.to_string())?;
            for a in batch.iter() {
                let changed = stmt
                    .execute(rusqlite::params![
                        serde_json::json!(a.palette).to_string(),
                        a.width,
                        a.height,
                        a.duration_sec,
                        a.fps,
                        a.codec,
                        a.id,
                        a.size_bytes,
                        a.modified_at,
                        a.abs_path
                    ])
                    .map_err(|e| e.to_string())?;
                if changed == 1 {
                    finish.execute([&a.id]).map_err(|e| e.to_string())?;
                }
            }
            Ok(())
        })?;
        done += batch.len();
        if done == total || last.elapsed() >= Duration::from_millis(400) {
            report(ImportProgress {
                done,
                total,
                phase: "enrichment",
                current_name: String::new(),
            });
            last = Instant::now();
        }
    }
    Ok(())
}

pub fn extract_palette(path: &Path) -> Vec<String> {
    let Ok(img) = image::open(path) else {
        return Vec::new();
    };
    let thumb = img
        .resize_exact(32, 32, image::imageops::FilterType::Nearest)
        .to_rgba8();
    dominant_colors(
        thumb
            .pixels()
            .filter(|p| p[3] > 16)
            .map(|p| [p[0], p[1], p[2]]),
    )
}

fn dominant_colors(pixels: impl Iterator<Item = [u8; 3]>) -> Vec<String> {
    let mut buckets = HashMap::new();
    for pixel in pixels {
        let (count, sums) = buckets
            .entry(pixel.map(|v| v / 16))
            .or_insert((0u32, [0u32; 3]));
        *count += 1;
        for (sum, v) in sums.iter_mut().zip(pixel) {
            *sum += u32::from(v);
        }
    }
    let mut sorted: Vec<_> = buckets.into_values().collect();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    let mut colors: Vec<[u32; 3]> = Vec::new();
    for (count, sums) in sorted {
        let rgb = sums.map(|v| v / count);
        if colors.iter().all(|other| {
            rgb.iter()
                .zip(other)
                .map(|(a, b)| a.abs_diff(*b).pow(2))
                .sum::<u32>()
                >= 36 * 36
        }) {
            colors.push(rgb);
            if colors.len() == 8 {
                break;
            }
        }
    }
    colors
        .into_iter()
        .map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        .collect()
}

#[test]
fn distinct_colors_only() {
    assert_eq!(
        dominant_colors([[15, 0, 0], [16, 0, 0], [15, 0, 0]].into_iter()),
        ["#0f0000"]
    );
    assert_eq!(
        dominant_colors((0..12).map(|i| [i % 4 * 60, i / 4 * 60, 0])).len(),
        8
    );
}
