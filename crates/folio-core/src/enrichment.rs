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
                if a.file_type == "image" {
                    a.palette = extract_palette(path)
                } else {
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
                    "UPDATE assets SET palette_json=?, width=coalesce(?,width),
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
    let thumb = img.thumbnail_exact(16, 16).to_rgb8();
    let mut buckets: HashMap<(u8, u8, u8), usize> = HashMap::new();
    for px in thumb.pixels() {
        let q = ((px[0] / 32) * 32, (px[1] / 32) * 32, (px[2] / 32) * 32);
        *buckets.entry(q).or_insert(0) += 1;
    }
    let mut sorted: Vec<((u8, u8, u8), usize)> = buckets.into_iter().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1));
    let mut colors: Vec<String> = sorted
        .into_iter()
        .take(5)
        .map(|((r, g, b), _)| format!("#{:02x}{:02x}{:02x}", r, g, b))
        .collect();
    if let Some(last) = colors.last().cloned() {
        colors.resize(5, last);
    }
    colors
}
