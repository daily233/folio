use crate::db::VaultDb;
use crate::models::Asset;
use chrono::{DateTime, Local};
use std::collections::HashMap;
use std::path::Path;
use walkdir::WalkDir;

pub fn classify_extension(ext: &str) -> (&'static str, String) {
    let upper = ext.to_ascii_uppercase();
    let file_type = match upper.as_str() {
        "PNG" | "JPG" | "JPEG" | "WEBP" | "GIF" | "BMP" | "TIFF" | "TIF" | "SVG" | "AVIF"
        | "RAW" | "DNG" | "CR2" | "CR3" | "NEF" | "ARW" | "ICO" | "HEIC" => "image",
        "MP4" | "MOV" | "MKV" | "WEBM" | "AVI" | "M4V" | "WMV" | "FLV" | "TS" => "video",
        "PDF" | "XLSX" | "XLS" | "CSV" | "PPTX" | "PPT" | "TXT" | "MD" | "DOCX" | "DOC"
        | "ODS" | "XML" | "LOG" | "INI" | "TOML" | "RTF" | "JSON" | "YAML" | "YML" => "doc",
        "BLEND" | "GLB" | "GLTF" | "FBX" | "OBJ" | "STL" | "USDZ" | "C4D" | "MAX" => "model3d",
        "PSD" | "PSB" | "AI" | "AEP" | "PRPROJ" | "FIG" | "SKETCH" | "XD" | "CDR" | "CLIP" => {
            "project"
        }
        "WAV" | "MP3" | "FLAC" | "AAC" | "OGG" | "M4A" | "AIFF" => "audio",
        _ => "doc",
    };
    let fmt = if upper.is_empty() {
        "FILE".to_string()
    } else if upper == "JPEG" {
        "JPG".to_string()
    } else if upper == "TIF" {
        "TIFF".to_string()
    } else {
        upper
    };
    (file_type, fmt)
}

pub fn default_folder_style(name: &str) -> (&'static str, &'static str) {
    let lower = name.to_ascii_lowercase();
    if lower.contains("anime") || lower.contains("影视") || lower.contains("动画") {
        ("film", "#f59e0b")
    } else if lower.contains("背景") || lower.contains("风景") || lower.contains("场景") {
        ("mountain", "#4ade80")
    } else if lower.contains("遮罩") || lower.contains("mask") {
        ("playBox", "#a78bfa")
    } else if lower.contains("叠加") || lower.contains("视频") || lower.contains("video") {
        ("playBox", "#60a5fa")
    } else if lower.contains("后期") {
        ("lamp", "#f87171")
    } else if lower.contains("图片") || lower.contains("摄影") || lower.contains("photo") {
        ("photos", "#ec4899")
    } else if lower.contains("pdf") {
        ("tray", "#f472b6")
    } else if lower.contains("excel") || lower.contains("表") {
        ("layers", "#34d399")
    } else if lower.contains("ppt") || lower.contains("演示") {
        ("slides", "#fb923c")
    } else if lower.contains("txt") || lower.contains("笔记") || lower.contains("文档") {
        ("nib", "#f472b6")
    } else if lower.contains("blender") || lower.contains("3d") || lower.contains("模型") {
        ("cube3d", "#22d3ee")
    } else if lower.contains("人物") || lower.contains("角色") {
        ("person", "#facc15")
    } else if lower.contains("音") || lower.contains("sfx") || lower.contains("audio") {
        ("audio", "#fbbf24")
    } else {
        ("folder", "#60a5fa")
    }
}

pub fn scan_vault(root: &Path, db: &VaultDb) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| format!("create vault root: {e}"))?;

    let mut folder_ids: HashMap<String, String> = HashMap::new();
    let mut existing_folders: Vec<String> = Vec::new();
    let mut existing_assets: Vec<String> = Vec::new();

    for entry in WalkDir::new(root)
        .min_depth(1)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !name.starts_with('.') && name != ".folio" && name != "Thumbs.db"
        })
        .filter_map(Result::ok)
    {
        let path = entry.path();
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        let rel_str = normalize_rel_path(rel);
        if rel_str.is_empty() {
            continue;
        }

        if entry.file_type().is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            let parent_rel = rel.parent().map(normalize_rel_path).filter(|s| !s.is_empty());
            let parent_id = parent_rel.and_then(|p| folder_ids.get(&p).cloned());
            let (icon, color) = default_folder_style(&name);
            let id = db.upsert_folder(
                &uuid::Uuid::new_v4().to_string(),
                parent_id.as_deref(),
                &name,
                &rel_str,
                icon,
                color,
            )?;
            folder_ids.insert(rel_str.clone(), id);
            existing_folders.push(rel_str);
        } else if entry.file_type().is_file() {
            let name = entry.file_name().to_string_lossy().to_string();
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let (file_type, format) = classify_extension(ext);
            let parent_rel = rel.parent().map(normalize_rel_path).filter(|s| !s.is_empty());
            let folder_id = parent_rel
                .and_then(|p| folder_ids.get(&p).cloned())
                .unwrap_or_default();

            let meta = std::fs::metadata(path).ok();
            let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified_at = meta.as_ref()
                .and_then(|m| m.modified().ok())
                .map(|t| {
                    let dt: DateTime<Local> = t.into();
                    dt.format("%Y-%m-%d %H:%M").to_string()
                })
                .unwrap_or_else(|| Local::now().format("%Y-%m-%d %H:%M").to_string());

            let created_at = meta.and_then(|m| m.created().ok())
                .map(|t| DateTime::<Local>::from(t).format("%Y-%m-%d %H:%M").to_string())
                .unwrap_or_else(|| modified_at.clone());
            let video = if file_type == "video" {
                crate::video_meta::inspect(path, &format)
            } else {
                Default::default()
            };

            let (width, height, palette) = if file_type == "image" && format != "SVG" && format != "RAW" {
                inspect_image_fast(path)
            } else {
                (video.width, video.height, Vec::new())
            };

            let asset = Asset {
                id: uuid::Uuid::new_v4().to_string(),
                name,
                relative_path: rel_str.clone(),
                abs_path: path.to_string_lossy().to_string(),
                folder_id,
                file_type: file_type.to_string(),
                format,
                size_bytes,
                width,
                height,
                duration_sec: video.duration,
                fps: video.fps,
                codec: video.codec,
                created_at,
                rating: 0,
                pinned: false,
                tags: Vec::new(),
                note: String::new(),
                palette,
                cover_path: None,
                drive_file_id: None,
                sync_status: "local".to_string(),
                modified_at,
            };

            db.upsert_scanned_asset(&asset)?;
            existing_assets.push(rel_str);
        }
    }

    db.prune_missing_assets(&existing_assets)?;
    db.prune_missing_folders(&existing_folders)?;
    Ok(())
}

pub fn normalize_rel_path(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn inspect_image_fast(path: &Path) -> (Option<u32>, Option<u32>, Vec<String>) {
    let dims = image::image_dimensions(path).ok();
    let (w, h) = match dims {
        Some((w, h)) => (Some(w), Some(h)),
        None => (None, None),
    };

    // Extract 5 representative palette swatches from a fast 16x16 downsample for small/medium images
    let palette = match std::fs::metadata(path) {
        Ok(m) if m.len() <= 25 * 1024 * 1024 => extract_palette(path),
        _ => Vec::new(),
    };
    (w, h, palette)
}

fn extract_palette(path: &Path) -> Vec<String> {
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
    sorted
        .into_iter()
        .take(5)
        .map(|((r, g, b), _)| format!("#{:02x}{:02x}{:02x}", r, g, b))
        .collect()
}
