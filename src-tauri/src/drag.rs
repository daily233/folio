use std::path::PathBuf;
use tauri::WebviewWindow;

/// Starts a native OS file drag-out session delivering the real local original files
/// (Windows OLE CF_HDROP / macOS NSDraggingSession / Linux GTK drag) directly to external apps
/// such as Photoshop, Figma, Premiere, Jianying, WeChat, or File Explorer.
pub fn start_native_file_drag(window: &WebviewWindow, paths: Vec<String>) -> Result<(), String> {
    let valid_paths: Vec<PathBuf> = paths
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect();

    if valid_paths.is_empty() {
        return Err("没有可拖出的有效本地原文件".to_string());
    }

    // Use the first image file as drag preview icon when available, otherwise use a 1x1 transparent PNG fallback.
    let preview_icon = pick_drag_icon(&valid_paths);

    let item = drag::DragItem::Files(valid_paths);
    let options = drag::Options {
        skip_animatation_on_cancel_or_failure: false,
        mode: drag::DragMode::Copy,
    };

    #[cfg(target_os = "linux")]
    let res = {
        let gtk_win = window
            .gtk_window()
            .map_err(|e| format!("gtk window handle failed: {e}"))?;
        drag::start_drag(&gtk_win, item, preview_icon, |_result, _cursor| {}, options)
    };

    #[cfg(not(target_os = "linux"))]
    let res = drag::start_drag(window, item, preview_icon, |_result, _cursor| {}, options);

    res.map_err(|e| format!("native drag failed: {e:?}"))
}

fn pick_drag_icon(paths: &[PathBuf]) -> drag::Image {
    for p in paths {
        if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            let lower = ext.to_ascii_lowercase();
            if matches!(lower.as_str(), "png" | "jpg" | "jpeg" | "webp") {
                if let Ok(img) = image::open(p) {
                    let thumb = img.thumbnail(96, 96);
                    let mut buf = std::io::Cursor::new(Vec::new());
                    if thumb.write_to(&mut buf, image::ImageFormat::Png).is_ok() {
                        return drag::Image::Raw(buf.into_inner());
                    }
                }
            }
        }
    }

    // Minimal valid 1x1 dark PNG fallback
    const FALLBACK_PNG: &[u8] = &[
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x60,
        0x60, 0x60, 0xF8, 0x0F, 0x00, 0x01, 0x04, 0x01, 0x00, 0x5E, 0x76, 0xA9, 0x74, 0x00, 0x00,
        0x00, 0x00, 0x49, 0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    drag::Image::Raw(FALLBACK_PNG.to_vec())
}
