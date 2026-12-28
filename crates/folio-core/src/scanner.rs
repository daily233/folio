use crate::db::{Cleanup, Database};
use crate::models::Asset;
use chrono::{DateTime, Local};
use std::collections::HashMap;
use std::path::Path;
use walkdir::WalkDir;

pub fn classify_extension(ext: &str) -> (&'static str, String) {
    let upper = ext.to_ascii_uppercase();
    let file_type = match upper.as_str() {
        "HDR" | "PNG" | "JPG" | "JPEG" | "WEBP" | "GIF" | "BMP" | "TIFF" | "TIF" | "SVG"
        | "AVIF" | "RAW" | "DNG" | "CR2" | "CR3" | "NEF" | "ARW" | "ICO" | "HEIC" => "image",
        "MP4" | "MOV" | "MKV" | "WEBM" | "AVI" | "M4V" | "WMV" | "FLV" | "TS" => "video",
        "PDF" | "XLSX" | "XLS" | "CSV" | "PPTX" | "PPT" | "TXT" | "MD" | "DOCX" | "DOC" | "ODS"
        | "XML" | "LOG" | "INI" | "TOML" | "RTF" | "JSON" | "YAML" | "YML" => "doc",
        "BLEND" | "GLB" | "GLTF" | "FBX" | "OBJ" | "STL" | "USDZ" | "C4D" | "MAX" => "model3d",
        "PSD" | "PSB" | "AI" | "AEP" | "PRPROJ" | "FIG" | "SKETCH" | "XD" | "CDR" | "CLIP" => {
            "project"
        }
        "WAV" | "MP3" | "FLAC" | "AAC" | "OGG" | "M4A" | "AIFF" | "WMA" | "OPUS" => "audio",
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

pub fn scan_vault<C: Cleanup>(root: &Path, db: &Database<C>) -> Result<Vec<Asset>, String> {
    let paths = WalkDir::new(root)
        .min_depth(1)
        .into_iter()
        .filter_entry(crate::import::visible)
        .map(|e| e.map(|entry| entry.into_path()).map_err(|e| e.to_string()))
        .collect::<Result<Vec<_>, _>>()?;
    index(root, db, paths, true, None)
}

pub fn scan_import<C: Cleanup>(
    root: &Path,
    db: &Database<C>,
    paths: &std::collections::HashSet<String>,
) -> Result<Vec<Asset>, String> {
    if paths.iter().any(|p| {
        p.is_empty()
            || Path::new(p)
                .components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
    }) {
        return Err("Invalid relative import path".into());
    }
    let mut paths: Vec<_> = paths.iter().map(|p| root.join(p)).collect();
    paths.sort();
    index(root, db, paths, false, None)
}

pub(crate) fn index<C: Cleanup>(
    root: &Path,
    db: &Database<C>,
    paths: Vec<std::path::PathBuf>,
    full: bool,
    clip: Option<(&crate::clip::Clip, Option<&str>)>,
) -> Result<Vec<Asset>, String> {
    let prints = if full {
        db.list_asset_fingerprints()?
    } else {
        HashMap::new()
    };
    let mut folder_ids = HashMap::new();
    let mut folders = db
        .conn
        .prepare("SELECT relative_path,id FROM folders")
        .map_err(|e| e.to_string())?;
    for pair in folders
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(|e| e.to_string())?
    {
        let (path, id) = pair.map_err(|e| e.to_string())?;
        folder_ids.insert(path, id);
    }
    let mut existing_folders = Vec::new();
    let mut existing_assets = Vec::new();
    let mut new_folders = vec![];
    let mut assets = vec![];
    for path in &paths {
        let metadata = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
        let rel = path.strip_prefix(root).map_err(|e| e.to_string())?;
        let rel_str = normalize_rel_path(rel);
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        if metadata.is_dir() {
            if !folder_ids.contains_key(&rel_str) {
                let id = uuid::Uuid::new_v4().to_string();
                let parent = rel
                    .parent()
                    .and_then(|p| folder_ids.get(&normalize_rel_path(p)).cloned());
                folder_ids.insert(rel_str.clone(), id.clone());
                new_folders.push((id, parent, name, rel_str.clone()));
            }
            existing_folders.push(rel_str);
        } else if metadata.is_file() {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            let (file_type, format) = classify_extension(ext);
            let parent_rel = rel
                .parent()
                .map(normalize_rel_path)
                .filter(|s| !s.is_empty());
            let folder_id = parent_rel
                .and_then(|p| folder_ids.get(&p).cloned())
                .unwrap_or_default();

            let size_bytes = metadata.len();
            let modified_at =
                DateTime::<Local>::from(metadata.modified().map_err(|e| e.to_string())?)
                    .format("%Y-%m-%d %H:%M:%S%.9f")
                    .to_string();
            existing_assets.push(rel_str.clone());
            // v0.2.8 stored minute precision. Preserve its cached palette on upgrade.
            if prints.get(&rel_str).is_some_and(|f| {
                f.1 == size_bytes
                    && (f.2 == modified_at || (f.2.len() == 16 && modified_at.starts_with(&f.2)))
            }) {
                continue;
            }
            let created_at = metadata
                .created()
                .map(|t| {
                    DateTime::<Local>::from(t)
                        .format("%Y-%m-%d %H:%M")
                        .to_string()
                })
                .unwrap_or_else(|_| modified_at.chars().take(16).collect());
            let (width, height) = if file_type == "image" {
                image::image_dimensions(path)
                    .map(|(w, h)| (Some(w), Some(h)))
                    .unwrap_or_default()
            } else {
                (None, None)
            };
            let palette = vec![];
            let asset = Asset {
                id: prints
                    .get(&rel_str)
                    .map(|f| f.0.clone())
                    .unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
                name,
                relative_path: rel_str.clone(),
                abs_path: path.to_string_lossy().to_string(),
                folder_id,
                file_type: file_type.to_string(),
                format,
                size_bytes,
                width,
                height,
                duration_sec: None,
                fps: None,
                codec: None,
                created_at,
                rating: 0,
                pinned: false,
                tags: Vec::new(),
                note: String::new(),
                source_url: None,
                palette,
                cover_path: None,
                drive_file_id: None,
                sync_status: "local".to_string(),
                modified_at,
            };

            assets.push(asset);
        }
    }
    db.batch(|| {
        for (id, parent, name, path) in new_folders {
            let (icon, color) = default_folder_style(&name);
            db.upsert_folder(&id, parent.as_deref(), &name, &path, icon, color)?;
        }
        let mut pending = db
            .conn
            .prepare("INSERT OR IGNORE INTO pending_metadata (asset_id) VALUES (?)")
            .map_err(|e| e.to_string())?;
        for a in &mut assets {
            a.id = db.upsert_scanned_asset(a)?;
            if let Some((input, id)) = clip {
                input.annotate(db, &a.id, id)?;
            }
            if matches!(a.file_type.as_str(), "image" | "video") {
                pending.execute([&a.id]).map_err(|e| e.to_string())?;
            }
        }
        if full {
            if prints.len() != existing_assets.len() || !assets.is_empty() {
                db.prune_missing_assets(&existing_assets)?;
            }
            db.prune_missing_folders(&existing_folders)?;
        }
        Ok(())
    })?;
    assets.retain(|a| matches!(a.file_type.as_str(), "image" | "video"));
    Ok(assets)
}

pub fn normalize_rel_path(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

#[test]
fn common_audio_extensions() {
    for ext in ["mp3", "wav", "flac", "ogg", "aac", "m4a", "wma", "opus"] {
        assert_eq!(classify_extension(ext).0, "audio")
    }
}
