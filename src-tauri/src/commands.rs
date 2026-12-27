use crate::db::VaultDb;
use crate::drag::start_native_file_drag;
use crate::drive_sync::DriveClient;
use crate::models::{DriveConfig, FolderNode, LibrarySnapshot, UpdateAssetMetaPayload};
use crate::scanner::{normalize_rel_path, scan_vault};
use crate::watcher::VaultWatcher;
use base64::Engine;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State, WebviewWindow};

pub struct VaultRuntime {
    pub root_path: PathBuf,
    pub db: VaultDb,
    pub _watcher: Option<VaultWatcher>,
}

pub struct AppState {
    pub runtime: Mutex<Option<VaultRuntime>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            runtime: Mutex::new(None),
        }
    }
}

fn default_vault_root() -> PathBuf {
    let base = dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("FolioVault")
}

fn snapshot_from_runtime(rt: &VaultRuntime) -> Result<LibrarySnapshot, String> {
    Ok(LibrarySnapshot {
        root_path: rt.root_path.to_string_lossy().to_string(),
        folders: rt.db.list_folder_tree()?,
        assets: rt.db.list_assets()?,
        drive_config: rt.db.get_drive_config()?,
        sync_logs: rt.db.list_sync_logs()?,
    })
}

#[tauri::command]
pub fn init_library(
    app: AppHandle,
    state: State<'_, AppState>,
    root_path: Option<String>,
) -> Result<LibrarySnapshot, String> {
    let root = root_path
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_vault_root);

    std::fs::create_dir_all(&root).map_err(|e| format!("create vault root: {e}"))?;
    let db_path = root.join(".folio").join("folio.db");
    let db = VaultDb::open(&db_path)?;
    scan_vault(&root, &db)?;

    let watcher = VaultWatcher::start(root.clone(), app).ok();
    let rt = VaultRuntime {
        root_path: root,
        db,
        _watcher: watcher,
    };
    let snap = snapshot_from_runtime(&rt)?;

    let mut guard = state.runtime.lock().map_err(|e| e.to_string())?;
    *guard = Some(rt);
    Ok(snap)
}

#[tauri::command]
pub fn get_library(state: State<'_, AppState>) -> Result<LibrarySnapshot, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard
        .as_ref()
        .ok_or_else(|| "库尚未初始化，请先调用 init_library".to_string())?;
    snapshot_from_runtime(rt)
}

#[tauri::command]
pub fn rescan_library(state: State<'_, AppState>) -> Result<LibrarySnapshot, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard
        .as_ref()
        .ok_or_else(|| "库尚未初始化".to_string())?;
    scan_vault(&rt.root_path, &rt.db)?;
    snapshot_from_runtime(rt)
}

#[tauri::command]
pub async fn create_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    parent_id: Option<String>,
    name: String,
    icon: String,
    color: String,
) -> Result<LibrarySnapshot, String> {
    let clean_name = sanitize_name(&name)?;
    let (folder_id, rel_path, mut drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;

        let rel_path = if let Some(ref pid) = parent_id {
            let parent = rt
                .db
                .get_folder_by_id(pid)?
                .ok_or_else(|| "父文件夹不存在".to_string())?;
            format!("{}/{}", parent.relative_path, clean_name)
        } else {
            clean_name.clone()
        };

        let disk_path = rt.root_path.join(rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        std::fs::create_dir_all(&disk_path).map_err(|e| format!("创建本地文件夹失败: {e}"))?;

        let new_id = uuid::Uuid::new_v4().to_string();
        let id = rt.db.upsert_folder(
            &new_id,
            parent_id.as_deref(),
            &clean_name,
            &rel_path,
            &icon,
            &color,
        )?;
        rt.db
            .append_sync_log("mkdir", &format!("本地新建目录：{}", rel_path), "ok")?;
        let cfg = rt.db.get_drive_config()?;
        (id, rel_path, cfg)
    };

    // Mirror subfolder to Google Drive if enabled
    if drive_cfg.enabled {
        let client = DriveClient::new();
        match client.ensure_nested_folder(&mut drive_cfg, &rel_path).await {
            Ok(drive_folder_id) => {
                if let Ok(guard) = state.runtime.lock() {
                    if let Some(rt) = guard.as_ref() {
                        let _ = rt.db.set_folder_drive_id(&folder_id, &drive_folder_id);
                        let _ = rt.db.save_drive_config(&drive_cfg);
                        let _ = rt.db.append_sync_log(
                            "drive_mkdir",
                            &format!("云端同步目录：{}", rel_path),
                            "ok",
                        );
                    }
                }
            }
            Err(err) => {
                if let Ok(guard) = state.runtime.lock() {
                    if let Some(rt) = guard.as_ref() {
                        let _ = rt.db.append_sync_log("drive_mkdir", &err, "error");
                    }
                }
            }
        }
    }

    let _ = app.emit("folio://sync-updated", ());
    get_library(state)
}

#[tauri::command]
pub fn update_folder_style(
    state: State<'_, AppState>,
    folder_id: String,
    icon: String,
    color: String,
) -> Result<LibrarySnapshot, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard.as_ref().ok_or("库尚未初始化")?;
    rt.db.update_folder_style(&folder_id, &icon, &color)?;
    snapshot_from_runtime(rt)
}

#[tauri::command]
pub fn set_folder_cover(
    state: State<'_, AppState>,
    folder_id: String,
    asset_id: String,
) -> Result<LibrarySnapshot, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard.as_ref().ok_or("库尚未初始化")?;
    rt.db.set_folder_cover(&folder_id, &asset_id)?;
    snapshot_from_runtime(rt)
}

#[tauri::command]
pub async fn delete_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    folder_id: String,
) -> Result<LibrarySnapshot, String> {
    let (rel_path, drive_ids, mut drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;
        let folder = rt
            .db
            .get_folder_by_id(&folder_id)?
            .ok_or_else(|| "文件夹不存在".to_string())?;
        let disk_path = rt
            .root_path
            .join(folder.relative_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if disk_path.exists() {
            std::fs::remove_dir_all(&disk_path).map_err(|e| format!("删除本地目录失败: {e}"))?;
        }
        let drive_ids = rt.db.delete_folder_by_prefix(&folder.relative_path)?;
        rt.db.append_sync_log(
            "rmdir",
            &format!("已删除目录：{}", folder.relative_path),
            "ok",
        )?;
        let cfg = rt.db.get_drive_config()?;
        (folder.relative_path, drive_ids, cfg)
    };

    if drive_cfg.enabled && drive_cfg.sync_deletions {
        let client = DriveClient::new();
        for did in drive_ids {
            let _ = client.delete_file(&mut drive_cfg, &did).await;
        }
        if let Ok(guard) = state.runtime.lock() {
            if let Some(rt) = guard.as_ref() {
                let _ = rt.db.append_sync_log(
                    "drive_rmdir",
                    &format!("云端同步删除目录：{}", rel_path),
                    "ok",
                );
            }
        }
    }

    let _ = app.emit("folio://sync-updated", ());
    get_library(state)
}

#[tauri::command]
pub async fn move_assets_to_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_ids: Vec<String>,
    target_folder_id: String,
) -> Result<LibrarySnapshot, String> {
    let (moved_drive_items, target_rel_folder, mut drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;

        let target_rel_folder = if target_folder_id.is_empty() {
            String::new()
        } else {
            rt.db
                .get_folder_by_id(&target_folder_id)?
                .ok_or_else(|| "目标文件夹不存在".to_string())?
                .relative_path
        };

        let target_dir = if target_rel_folder.is_empty() {
            rt.root_path.clone()
        } else {
            rt.root_path
                .join(target_rel_folder.replace('/', std::path::MAIN_SEPARATOR_STR))
        };
        std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

        let mut moved_drive = Vec::new();
        for aid in &asset_ids {
            if let Some(asset) = rt.db.get_asset(aid)? {
                let src = PathBuf::from(&asset.abs_path);
                let dst = unique_dest_path(&target_dir, &asset.name);
                if src.exists() && src != dst {
                    std::fs::rename(&src, &dst)
                        .or_else(|_| {
                            std::fs::copy(&src, &dst)?;
                            std::fs::remove_file(&src)
                        })
                        .map_err(|e| format!("移动文件失败: {e}"))?;
                }
                let new_rel = dst
                    .strip_prefix(&rt.root_path)
                    .map(normalize_rel_path)
                    .unwrap_or_else(|_| asset.relative_path.clone());
                rt.db.update_asset_location(
                    aid,
                    &target_folder_id,
                    &new_rel,
                    &dst.to_string_lossy(),
                )?;
                if let Some(did) = asset.drive_file_id {
                    moved_drive.push((aid.clone(), did, dst, asset.name));
                } else {
                    moved_drive.push((aid.clone(), String::new(), dst, asset.name));
                }
            }
        }
        rt.db.append_sync_log(
            "move",
            &format!(
                "移动 {} 项至 {}",
                asset_ids.len(),
                if target_rel_folder.is_empty() {
                    "根目录"
                } else {
                    &target_rel_folder
                }
            ),
            "ok",
        )?;
        let cfg = rt.db.get_drive_config()?;
        (moved_drive, target_rel_folder, cfg)
    };

    if drive_cfg.enabled {
        let client = DriveClient::new();
        for (aid, did, dst_path, fname) in moved_drive_items {
            let res = if !did.is_empty() {
                client
                    .move_file(&mut drive_cfg, &did, &target_rel_folder)
                    .await
                    .map(|_| did)
            } else {
                client
                    .upload_file(&mut drive_cfg, &dst_path, &fname, &target_rel_folder, None)
                    .await
            };
            if let Ok(guard) = state.runtime.lock() {
                if let Some(rt) = guard.as_ref() {
                    match res {
                        Ok(new_did) => {
                            let _ = rt.db.set_asset_drive_state(&aid, Some(&new_did), "synced");
                        }
                        Err(err) => {
                            let _ = rt.db.append_sync_log("drive_move", &err, "error");
                        }
                    }
                }
            }
        }
    }

    let _ = app.emit("folio://sync-updated", ());
    get_library(state)
}

#[tauri::command]
pub async fn update_asset_meta(
    state: State<'_, AppState>,
    payload: UpdateAssetMetaPayload,
) -> Result<LibrarySnapshot, String> {
    let (renamed_drive, mut drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;
        let existing = rt
            .db
            .get_asset(&payload.asset_id)?
            .ok_or_else(|| "文件不存在".to_string())?;

        let mut new_rel = None;
        let mut new_abs = None;
        let mut renamed_drive = None;

        if let Some(ref new_name_raw) = payload.name {
            let clean = sanitize_name(new_name_raw)?;
            if clean != existing.name {
                let src = PathBuf::from(&existing.abs_path);
                if let Some(parent) = src.parent() {
                    let dst = parent.join(&clean);
                    if src.exists() {
                        std::fs::rename(&src, &dst).map_err(|e| format!("重命名失败: {e}"))?;
                    }
                    new_rel = dst.strip_prefix(&rt.root_path).ok().map(normalize_rel_path);
                    new_abs = Some(dst.to_string_lossy().to_string());
                    if let Some(did) = existing.drive_file_id.clone() {
                        renamed_drive = Some((did, clean));
                    }
                }
            }
        }

        rt.db.update_asset_meta(
            &payload.asset_id,
            payload.name.as_deref(),
            new_rel.as_deref(),
            new_abs.as_deref(),
            payload.tags.as_deref(),
            payload.note.as_deref(),
            payload.rating,
            payload.pinned,
        )?;
        let cfg = rt.db.get_drive_config()?;
        (renamed_drive, cfg)
    };

    if drive_cfg.enabled {
        if let Some((did, new_name)) = renamed_drive {
            let client = DriveClient::new();
            let _ = client.rename_file(&mut drive_cfg, &did, &new_name).await;
        }
    }

    get_library(state)
}

#[tauri::command]
pub async fn delete_assets(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_ids: Vec<String>,
) -> Result<LibrarySnapshot, String> {
    let (removed_drive_ids, names, mut drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;

        let mut drive_ids = Vec::new();
        let mut names = Vec::new();
        for aid in &asset_ids {
            if let Some(asset) = rt.db.delete_asset(aid)? {
                let p = PathBuf::from(&asset.abs_path);
                if p.exists() {
                    let _ = std::fs::remove_file(&p);
                }
                names.push(asset.name);
                if let Some(did) = asset.drive_file_id {
                    drive_ids.push(did);
                }
            }
        }
        let summary = if names.len() == 1 {
            names[0].clone()
        } else {
            format!("{} 个文件", names.len())
        };
        rt.db
            .append_sync_log("delete", &format!("本地已删除：{}", summary), "ok")?;
        let cfg = rt.db.get_drive_config()?;
        (drive_ids, summary, cfg)
    };

    if drive_cfg.enabled && drive_cfg.sync_deletions && !removed_drive_ids.is_empty() {
        let client = DriveClient::new();
        for did in removed_drive_ids {
            let _ = client.delete_file(&mut drive_cfg, &did).await;
        }
        if let Ok(guard) = state.runtime.lock() {
            if let Some(rt) = guard.as_ref() {
                let mode_str = if drive_cfg.delete_mode == "permanent" {
                    "彻底删除"
                } else {
                    "移至回收站"
                };
                let _ = rt.db.append_sync_log(
                    "drive_delete",
                    &format!("Google Drive 已同步{}：{}", mode_str, names),
                    "ok",
                );
            }
        }
    }

    let _ = app.emit("folio://sync-updated", ());
    get_library(state)
}

#[tauri::command]
pub async fn import_files(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    target_folder_id: Option<String>,
) -> Result<LibrarySnapshot, String> {
    let (copied_items, target_rel, mut drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;

        let target_rel = match target_folder_id.as_deref() {
            Some(fid) if !fid.is_empty() => rt
                .db
                .get_folder_by_id(fid)?
                .map(|f| f.relative_path)
                .unwrap_or_default(),
            _ => String::new(),
        };
        let target_dir = if target_rel.is_empty() {
            rt.root_path.clone()
        } else {
            rt.root_path
                .join(target_rel.replace('/', std::path::MAIN_SEPARATOR_STR))
        };
        std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;

        let mut copied = Vec::new();
        for p in paths {
            let src = PathBuf::from(&p);
            if !src.is_file() {
                continue;
            }
            let fname = src
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "file".into());
            let dst = unique_dest_path(&target_dir, &fname);
            std::fs::copy(&src, &dst).map_err(|e| format!("导入复制失败: {e}"))?;
            copied.push((dst, fname));
        }

        scan_vault(&rt.root_path, &rt.db)?;
        rt.db.append_sync_log(
            "import",
            &format!("已导入 {} 个文件", copied.len()),
            "ok",
        )?;
        let cfg = rt.db.get_drive_config()?;
        (copied, target_rel, cfg)
    };

    if drive_cfg.enabled {
        let client = DriveClient::new();
        for (dst_path, fname) in copied_items {
            if let Ok(did) = client
                .upload_file(&mut drive_cfg, &dst_path, &fname, &target_rel, None)
                .await
            {
                if let Ok(guard) = state.runtime.lock() {
                    if let Some(rt) = guard.as_ref() {
                        if let Ok(assets) = rt.db.list_assets() {
                            if let Some(found) = assets
                                .into_iter()
                                .find(|a| Path::new(&a.abs_path) == dst_path)
                            {
                                let _ =
                                    rt.db
                                        .set_asset_drive_state(&found.id, Some(&did), "synced");
                            }
                        }
                    }
                }
            }
        }
    }

    let _ = app.emit("folio://sync-updated", ());
    get_library(state)
}

#[tauri::command]
pub fn start_native_drag(window: WebviewWindow, paths: Vec<String>) -> Result<(), String> {
    start_native_file_drag(&window, paths)
}

#[tauri::command]
pub fn open_in_default_app(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &path])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn reveal_in_explorer(path: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .args(["/select,", &path])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .args(["-R", &path])
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        let parent = Path::new(&path)
            .parent()
            .unwrap_or_else(|| Path::new(&path));
        std::process::Command::new("xdg-open")
            .arg(parent)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn copy_file_to_clipboard(paths: Vec<String>) -> Result<(), String> {
    if paths.is_empty() {
        return Ok(());
    }
    #[cfg(target_os = "windows")]
    {
        let escaped: Vec<String> = paths
            .iter()
            .map(|p| format!("'{}'", p.replace('\'', "''")))
            .collect();
        let cmd = format!("Set-Clipboard -Path {}", escaped.join(","));
        std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &cmd])
            .status()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "set the clipboard to (POSIX file \"{}\")",
            paths[0].replace('"', "\\\"")
        );
        std::process::Command::new("osascript")
            .args(["-e", &script])
            .status()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "linux")]
    {
        let _ = paths;
    }
    Ok(())
}

#[tauri::command]
pub fn save_video_cover(
    state: State<'_, AppState>,
    asset_id: String,
    png_base64: String,
) -> Result<LibrarySnapshot, String> {
    let raw_b64 = png_base64
        .split_once(',')
        .map(|(_, b)| b)
        .unwrap_or(&png_base64);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw_b64)
        .map_err(|e| format!("decode cover png: {e}"))?;

    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard.as_ref().ok_or("库尚未初始化")?;
    let covers_dir = rt.root_path.join(".folio").join("covers");
    std::fs::create_dir_all(&covers_dir).map_err(|e| e.to_string())?;
    let cover_path = covers_dir.join(format!("{asset_id}.png"));
    std::fs::write(&cover_path, bytes).map_err(|e| e.to_string())?;
    rt.db
        .set_asset_cover(&asset_id, &cover_path.to_string_lossy())?;
    snapshot_from_runtime(rt)
}

#[tauri::command]
pub fn save_captured_frame(png_base64: String, save_path: String) -> Result<(), String> {
    let raw_b64 = png_base64
        .split_once(',')
        .map(|(_, b)| b)
        .unwrap_or(&png_base64);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw_b64)
        .map_err(|e| format!("decode frame png: {e}"))?;
    std::fs::write(&save_path, bytes).map_err(|e| format!("write frame: {e}"))
}

#[tauri::command]
pub fn read_text_preview(path: String) -> Result<String, String> {
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let slice = if bytes.len() > 12_000 {
        &bytes[..12_000]
    } else {
        &bytes[..]
    };
    Ok(String::from_utf8_lossy(slice).to_string())
}

#[tauri::command]
pub fn update_drive_config(
    state: State<'_, AppState>,
    config: DriveConfig,
) -> Result<LibrarySnapshot, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard.as_ref().ok_or("库尚未初始化")?;
    rt.db.save_drive_config(&config)?;
    snapshot_from_runtime(rt)
}

#[tauri::command]
pub async fn start_google_oauth(
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
    root_folder_name: String,
) -> Result<LibrarySnapshot, String> {
    if client_id.trim().is_empty() {
        return Err("请先填入 Google OAuth Client ID".to_string());
    }

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("bind oauth loopback: {e}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");
    let scope = "https://www.googleapis.com/auth/drive";

    let auth_url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?client_id={}&redirect_uri={}&response_type=code&scope={}&access_type=offline&prompt=consent",
        urlencoding::encode(&client_id),
        urlencoding::encode(&redirect_uri),
        urlencoding::encode(scope)
    );

    open_in_default_app(auth_url)?;

    // Wait for OAuth callback on loopback
    let (mut stream, _) = tokio::time::timeout(
        std::time::Duration::from_secs(120),
        listener.accept(),
    )
    .await
    .map_err(|_| "Google 登录超时（120秒）".to_string())?
    .map_err(|e| e.to_string())?;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut buf = vec![0u8; 4096];
    let n = stream.read(&mut buf).await.map_err(|e| e.to_string())?;
    let req_str = String::from_utf8_lossy(&buf[..n]);
    let code = extract_query_param(&req_str, "code")
        .ok_or_else(|| "未收到 Google 授权码".to_string())?;

    let html_resp = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<html><body style='background:#18181b;color:#f4f4f5;font-family:sans-serif;display:flex;align-items:center;justify-content:center;height:100vh'><div><h2>✓ Google Drive 已连接 Folio</h2><p>可以关闭此页面返回应用。</p></div></body></html>";
    let _ = stream.write_all(html_resp.as_bytes()).await;

    let mut cfg = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;
        let mut c = rt.db.get_drive_config()?;
        c.client_id = client_id;
        c.client_secret = client_secret;
        if !root_folder_name.trim().is_empty() {
            c.root_folder_name = root_folder_name.trim().to_string();
        }
        c
    };

    let client = DriveClient::new();
    client
        .exchange_auth_code(&mut cfg, &code, &redirect_uri)
        .await?;

    {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;
        rt.db.save_drive_config(&cfg)?;
        rt.db.append_sync_log(
            "oauth",
            &format!(
                "已连接 Google Drive ({})",
                cfg.account_email.as_deref().unwrap_or("已授权")
            ),
            "ok",
        )?;
    }

    get_library(state)
}

#[tauri::command]
pub async fn sync_drive_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibrarySnapshot, String> {
    let (folders, assets, mut cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;
        let cfg = rt.db.get_drive_config()?;
        if !cfg.enabled {
            return Err("请先连接并启用 Google Drive 同步".to_string());
        }
        (rt.db.list_folder_tree()?, rt.db.list_assets()?, cfg)
    };

    let client = DriveClient::new();
    let mut flat_folders = Vec::new();
    flatten_folders(&folders, &mut flat_folders);
    for f in flat_folders {
        if f.drive_folder_id.is_none() {
            if let Ok(did) = client.ensure_nested_folder(&mut cfg, &f.relative_path).await {
                if let Ok(guard) = state.runtime.lock() {
                    if let Some(rt) = guard.as_ref() {
                        let _ = rt.db.set_folder_drive_id(&f.id, &did);
                    }
                }
            }
        }
    }

    let mut uploaded = 0usize;
    for a in assets {
        if a.drive_file_id.is_none() {
            let folder_rel = Path::new(&a.relative_path)
                .parent()
                .map(normalize_rel_path)
                .unwrap_or_default();
            if let Ok(did) = client
                .upload_file(&mut cfg, Path::new(&a.abs_path), &a.name, &folder_rel, None)
                .await
            {
                uploaded += 1;
                if let Ok(guard) = state.runtime.lock() {
                    if let Some(rt) = guard.as_ref() {
                        let _ = rt.db.set_asset_drive_state(&a.id, Some(&did), "synced");
                    }
                }
            }
        }
    }

    if let Ok(guard) = state.runtime.lock() {
        if let Some(rt) = guard.as_ref() {
            let _ = rt.db.save_drive_config(&cfg);
            let _ = rt.db.append_sync_log(
                "sync",
                &format!("全量同步完成（新增上传 {} 项）", uploaded),
                "ok",
            );
        }
    }

    let _ = app.emit("folio://sync-updated", ());
    get_library(state)
}

fn flatten_folders(nodes: &[FolderNode], out: &mut Vec<FolderNode>) {
    for n in nodes {
        out.push(n.clone());
        flatten_folders(&n.children, out);
    }
}

fn sanitize_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
    {
        return Err("名称包含非法字符".to_string());
    }
    Ok(trimmed.to_string())
}

fn unique_dest_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(filename);
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for i in 1..1000 {
        let next = dir.join(format!("{stem} ({i}){ext}"));
        if !next.exists() {
            return next;
        }
    }
    candidate
}

fn extract_query_param(http_req: &str, key: &str) -> Option<String> {
    let first_line = http_req.lines().next()?;
    let path = first_line.split_whitespace().nth(1)?;
    let (_, query) = path.split_once('?')?;
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            if k == key {
                return urlencoding::decode(v).ok().map(|s| s.into_owned());
            }
        }
    }
    None
}
