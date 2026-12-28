mod bulk;
mod jobs;
pub mod network;
use folio_core::{delete::LocalDeleteMode, import::ImportMode};
use jobs::{enqueue, DriveJob};
pub mod boards;
use crate::db::VaultDb;
use crate::drag::start_native_file_drag;
use crate::drive_sync::DriveClient;
use crate::models::{DriveConfig, FolderNode, LibrarySnapshot, UpdateAssetMetaPayload};
use crate::scanner::{normalize_rel_path, scan_vault};
use crate::storage::{self, AppConfig};
use crate::watcher::VaultWatcher;
use base64::Engine;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::Manager;
use tauri::{AppHandle, Emitter, State, WebviewWindow};
use tauri_plugin_opener::OpenerExt;

pub struct VaultRuntime {
    pub root_path: PathBuf,
    pub db: VaultDb,
    pub _watcher: Option<VaultWatcher>,
}

pub struct AppState {
    drive: jobs::Queue<(AppHandle, DriveJob)>,
    metadata: jobs::Queue<(AppHandle, (PathBuf, Vec<crate::models::Asset>))>,
    // Serialize local mutations independently of background network IO.
    operations: tokio::sync::Mutex<()>,
    pub runtime: crate::media_server::Runtime,
    media: Result<crate::media_server::Info, String>,
}

impl AppState {
    fn invalidate_media(&self) {
        if let Ok(info) = &self.media {
            info.invalidate();
        }
    }

    pub fn new() -> Self {
        let runtime = std::sync::Arc::new(Mutex::new(None));
        Self {
            media: crate::media_server::start(runtime.clone()).map_err(|e| e.to_string()),
            operations: Default::default(),
            drive: Default::default(),
            metadata: Default::default(),
            runtime,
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
        drive_config: {
            let mut cfg = rt.db.get_drive_config()?;
            cfg.connected = cfg.access_token.take().is_some();
            cfg.refresh_token = None;
            cfg.has_builtin_oauth = crate::drive_sync::builtin().is_some();
            cfg
        },
        sync_logs: rt.db.list_sync_logs()?,
    })
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_config_dir()
        .map_err(|e| e.to_string())?
        .join("app_config.json"))
}

fn load_runtime(
    app: &AppHandle,
    root: PathBuf,
    source: Option<&Path>,
) -> Result<(VaultRuntime, LibrarySnapshot), String> {
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    std::fs::read_dir(&root).map_err(|e| e.to_string())?;
    let mut db = VaultDb::open(&root.join(".folio/folio.db"))?;
    let config = config_path(app)?;
    let exe = std::env::current_exe().ok();
    let install = exe.as_deref().and_then(Path::parent).unwrap_or(&root);
    db.cache = crate::thumbnails::Cache::load(install, &config, &root);
    if let Some(old) = source {
        db.remap_paths(old, &root)?
    }
    scan_vault(&root, &db)?;
    let watcher = VaultWatcher::start(root.clone(), app.clone())?;
    let rt = VaultRuntime {
        root_path: root,
        db,
        _watcher: Some(watcher),
    };
    let snap = snapshot_from_runtime(&rt)?;
    let work = folio_core::enrichment::pending(&rt.db, &snap.assets)?;
    jobs::schedule(app, rt.root_path.clone(), work)?;
    Ok((rt, snap))
}

#[tauri::command]
pub fn get_storage_settings(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard.as_ref().ok_or("库尚未初始化")?;
    let cfg = AppConfig::load(&config_path(&app)?);
    Ok(
        serde_json::json!({"importMode":cfg.import_mode,"localDeleteMode":cfg.local_delete_mode,"vaultRoot":rt.root_path,"defaultVaultRoot":default_vault_root(),"recentVaults":cfg.recent_vaults}),
    )
}

#[tauri::command]
pub async fn set_storage_modes(
    app: AppHandle,
    state: State<'_, AppState>,
    import_mode: ImportMode,
    local_delete_mode: LocalDeleteMode,
) -> Result<(), String> {
    let _operation = state.operations.lock().await;
    let path = config_path(&app)?;
    let mut cfg = AppConfig::load(&path);
    cfg.import_mode = import_mode;
    cfg.local_delete_mode = local_delete_mode;
    let root = state.read(|rt| Ok(rt.root_path.clone()))?;
    cfg.select(&path, &root).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn init_library(
    app: AppHandle,
    state: State<'_, AppState>,
    root_path: Option<String>,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    state.drive.drain().await?;
    state.metadata.drain().await?;
    let app_handle = app.clone();
    let path = config_path(&app)?;
    let cfg = AppConfig::load(&path);
    state.invalidate_media();
    let (rt, snap) = tokio::task::spawn_blocking(move || {
        if let Some(input) = root_path.filter(|s| !s.trim().is_empty()) {
            let pair = load_runtime(&app, PathBuf::from(input), None)?;
            AppConfig::load(&path)
                .select(&path, &pair.0.root_path)
                .map_err(|e| e.to_string())?;
            Ok::<_, String>(pair)
        } else {
            cfg.vault_root
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
                .and_then(|root| load_runtime(&app, root, None).ok())
                .map(Ok)
                .unwrap_or_else(|| load_runtime(&app, default_vault_root(), None))
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    *state.runtime.lock().map_err(|e| e.to_string())? = Some(rt);
    network::start(&state, &app_handle);
    Ok(snap)
}

#[tauri::command]
pub async fn switch_vault_directory(
    app: AppHandle,
    state: State<'_, AppState>,
    target_path: String,
    migrate_existing: bool,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    state.drive.drain().await?;
    state.metadata.drain().await?;
    let path = config_path(&app)?;
    state.invalidate_media();
    let (old, cache, _pause) = state.read(|rt| {
        Ok((
            rt.root_path.clone(),
            rt.db.cache.as_ref().map(|c| c.dir().to_owned()),
            rt._watcher.as_ref().map(VaultWatcher::pause),
        ))
    })?;
    let new = storage::target(&old, &target_path, migrate_existing)?;
    if cache.is_some_and(|dir| new.starts_with(&dir) || dir.starts_with(&new)) {
        return Err("请选择与缩略图缓存分离的资产库目录".into());
    }
    if migrate_existing {
        state.runtime.lock().map_err(|e| e.to_string())?.take();
    }
    let source = old.clone();
    let handle = app.clone();
    let result = tokio::task::spawn_blocking(move || {
        if migrate_existing {
            storage::copy_tree(&source, &new).map_err(|e| e.to_string())?;
        }
        let pair = load_runtime(
            &handle,
            new.clone(),
            migrate_existing.then_some(source.as_path()),
        )?;
        let mut cfg = AppConfig::load(&path);
        cfg.remember(&source);
        cfg.select(&path, &new).map_err(|e| e.to_string())?;
        Ok::<_, String>(pair)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    match result {
        Ok((rt, snap)) => {
            *state.runtime.lock().map_err(|e| e.to_string())? = Some(rt);
            Ok(snap)
        }
        Err(e) => {
            if migrate_existing {
                let rt = load_runtime(&app, old, None)?.0;
                *state.runtime.lock().map_err(|e| e.to_string())? = Some(rt);
            }
            Err(e)
        }
    }
}

#[tauri::command]
pub async fn get_library(state: State<'_, AppState>) -> Result<LibrarySnapshot, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard
        .as_ref()
        .ok_or_else(|| "库尚未初始化，请先调用 init_library".to_string())?;
    snapshot_from_runtime(rt)
}

#[tauri::command]
pub async fn rescan_library(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    state
        .disk(&app, "scan", |rt, app, _| {
            let work = scan_vault(&rt.root_path, &rt.db)?;
            jobs::schedule(app, rt.root_path.clone(), work)
        })
        .await?;
    state.read(snapshot_from_runtime)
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
    let _operation = state.operations.lock().await;
    let clean_name = sanitize_name(&name)?;
    let (rel_path, drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;

        let _pause = rt._watcher.as_ref().map(VaultWatcher::pause);
        let rel_path = if let Some(ref pid) = parent_id {
            let parent = rt
                .db
                .get_folder_by_id(pid)?
                .ok_or_else(|| "父文件夹不存在".to_string())?;
            format!("{}/{}", parent.relative_path, clean_name)
        } else {
            clean_name.clone()
        };

        let disk_path = rt
            .root_path
            .join(rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        std::fs::create_dir_all(&disk_path).map_err(|e| format!("创建本地文件夹失败: {e}"))?;

        let new_id = uuid::Uuid::new_v4().to_string();
        rt.db.upsert_folder(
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
        (rel_path, cfg)
    };

    if drive_cfg.enabled {
        enqueue(&app, DriveJob::Index([rel_path].into()))?;
    }
    state.read(snapshot_from_runtime)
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
    bulk::remove(&state, &app, vec![], Some(folder_id)).await
}

#[tauri::command]
pub async fn move_assets_to_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_ids: Vec<String>,
    target_folder_id: String,
) -> Result<LibrarySnapshot, String> {
    bulk::relocate(&state, &app, asset_ids, target_folder_id).await
}

#[tauri::command]
pub async fn update_asset_meta(
    app: AppHandle,
    state: State<'_, AppState>,
    payload: UpdateAssetMetaPayload,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    let (renamed_drive, drive_cfg) = {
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
                let _pause = rt._watcher.as_ref().map(VaultWatcher::pause);
                state.invalidate_media();
                let src = PathBuf::from(&existing.abs_path);
                if let Some(parent) = src.parent() {
                    let dst = parent.join(&clean);
                    if src.exists() {
                        std::fs::rename(&src, &dst).map_err(|e| format!("重命名失败: {e}"))?;
                    }
                    new_rel = dst.strip_prefix(&rt.root_path).ok().map(normalize_rel_path);
                    new_abs = Some(dst.to_string_lossy().to_string());
                    renamed_drive = Some(payload.asset_id.clone());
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
        if let Some(id) = renamed_drive {
            enqueue(&app, DriveJob::Relocate(vec![id]))?;
        }
    }
    state.read(snapshot_from_runtime)
}

#[tauri::command]
pub async fn delete_assets(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_ids: Vec<String>,
) -> Result<LibrarySnapshot, String> {
    bulk::remove(&state, &app, asset_ids, None).await
}

#[cfg(test)]
fn import_tree(
    root: &Path,
    target: &Path,
    paths: Vec<String>,
    cache: Option<&Path>,
) -> Result<folio_core::import::Imported, String> {
    folio_core::import::import_tree(root, target, paths, cache, ImportMode::Copy, |_| {})
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    snapshot: LibrarySnapshot,
    files: usize,
    directories: usize,
    pending: bool,
}

#[tauri::command]
pub async fn import_files(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    target_folder_id: Option<String>,
) -> Result<ImportResult, String> {
    let _operation = state.operations.lock().await;
    let (copied, pending) = state
        .disk(&app, "import", move |rt, app, cfg| {
            let target = match target_folder_id {
                Some(id) => rt.root_path.join(
                    rt.db
                        .get_folder_by_id(&id)?
                        .ok_or("目标目录不存在")?
                        .relative_path,
                ),
                None => rt.root_path.clone(),
            };
            let copied = folio_core::import::import_tree(
                &rt.root_path,
                &target,
                paths,
                rt.db.cache.as_ref().map(|c| c.dir()),
                cfg.import_mode,
                |p| {
                    let _ = app.emit("folio://job-progress", p);
                },
            )?;
            if copied.paths.is_empty() {
                return Ok((copied, false));
            }
            let work = crate::scanner::scan_import(&rt.root_path, &rt.db, &copied.paths)?;
            rt.db.append_sync_log(
                "import",
                &format!(
                    "导入 {} 个文件，{} 个目录",
                    copied.files,
                    copied.paths.len() - copied.files
                ),
                "ok",
            )?;
            jobs::schedule(app, rt.root_path.clone(), work)?;
            Ok((copied, rt.db.get_drive_config()?.enabled))
        })
        .await?;
    let directories = copied.paths.len() - copied.files;
    if pending {
        enqueue(&app, DriveJob::Index(copied.paths))?;
    }
    Ok(ImportResult {
        snapshot: state.read(snapshot_from_runtime)?,
        files: copied.files,
        directories,
        pending,
    })
}

#[test]
fn import_skips_cache_tree_and_direct_files() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("library");
    let source = tmp.path().join("source");
    let dir = source.join("cache/thumbnails");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    let small = dir.join("example.jpg");
    std::fs::write(&small, b"cache").unwrap();
    std::fs::write(source.join("original.jpg"), b"original").unwrap();
    let paths = [source, small].map(|p| p.to_string_lossy().into_owned());
    let cache = dunce::canonicalize(dir).unwrap();
    let result = import_tree(&root, &root, paths.to_vec(), Some(&cache)).unwrap();
    assert_eq!(result.files, 1);
    assert!(!root.join("source/cache/thumbnails").exists());
    assert!(root.join("source/original.jpg").exists());
}

#[test]
fn recursive_import() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    let target = root.join("target");
    let source = tmp.path().join("素材");
    std::fs::create_dir_all(&target).unwrap();
    std::fs::create_dir_all(source.join("sub/empty")).unwrap();
    std::fs::write(source.join("sub/a.txt"), "中文").unwrap();
    let paths = |p: &Path| vec![p.to_str().unwrap().to_string()];
    let result = import_tree(&root, &target, paths(&source), None).unwrap();
    assert_eq!(result.files, 1);
    assert!(result.paths.contains("target/素材/sub/empty"));
    let db = VaultDb::open(&root.join(".folio/folio.db")).unwrap();
    scan_vault(&root, &db).unwrap();
    assert_eq!(
        db.list_assets().unwrap()[0].relative_path,
        "target/素材/sub/a.txt"
    );
    for path in [
        &root,
        &target,
        &target.join("素材/sub/a.txt"),
        &tmp.path().to_owned(),
    ] {
        assert!(import_tree(&root, &target, paths(path), None)
            .unwrap()
            .paths
            .is_empty());
    }
    import_tree(&root, &target, paths(&source), None).unwrap();
    assert!(target.join("素材 (1)/sub/a.txt").exists());
    let mut mixed = paths(&target.join("素材/sub/a.txt"));
    mixed.extend(paths(&source.join("sub/a.txt")));
    mixed.extend(paths(&source.join("sub/a.txt")));
    let imported = import_tree(&root, &target, mixed, None).unwrap();
    assert_eq!(imported.files, 2);
    assert_eq!(
        std::fs::read_to_string(target.join("a (1).txt")).unwrap(),
        "中文"
    );
}

#[tauri::command]
pub fn start_native_drag(window: WebviewWindow, paths: Vec<String>) -> Result<(), String> {
    start_native_file_drag(&window, paths)
}

#[tauri::command]
pub fn open_in_default_app(app: AppHandle, path: String) -> Result<(), String> {
    if path.starts_with("https://") || path.starts_with("http://") {
        app.opener().open_url(path, None::<&str>)
    } else {
        app.opener().open_path(path, None::<&str>)
    }
    .map_err(|e| e.to_string())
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
        use std::os::windows::process::CommandExt;
        std::process::Command::new("powershell")
            .creation_flags(0x08000000)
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
    crate::thumbnails::save_cover(rt, &asset_id, &bytes)?;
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
pub async fn update_drive_config(
    state: State<'_, AppState>,
    config: DriveConfig,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    state.drive.drain().await?;
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard.as_ref().ok_or("库尚未初始化")?;
    let mut cfg = rt.db.get_drive_config()?;
    cfg.enabled = config.enabled && cfg.access_token.is_some();
    cfg.sync_deletions = config.sync_deletions;
    cfg.delete_mode = config.delete_mode;
    if cfg.access_token.is_none() {
        cfg.client_id = config.client_id;
        cfg.client_secret = config.client_secret;
    }
    if cfg.root_folder_name != config.root_folder_name {
        cfg.root_folder_name = config.root_folder_name;
        cfg.root_folder_id = None;
        rt.db.reset_drive_mapping(&cfg)?;
    } else {
        rt.db.save_drive_config(&cfg)?
    }
    snapshot_from_runtime(rt)
}

#[tauri::command]
pub async fn disconnect_google_drive(
    state: State<'_, AppState>,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    state.drive.drain().await?;
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard.as_ref().ok_or("库尚未初始化")?;
    let mut cfg = rt.db.get_drive_config()?;
    cfg.access_token = None;
    cfg.refresh_token = None;
    cfg.token_expires_at = None;
    cfg.account_email = None;
    cfg.enabled = false;
    // Keep inactive mappings for re-login to the same Drive root.
    cfg.last_page_token = None;
    rt.db.save_drive_config(&cfg)?;
    rt.db
        .append_sync_log("oauth", "已退出 Google Drive", "ok")?;
    snapshot_from_runtime(rt)
}

#[tauri::command]
pub async fn start_google_oauth(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
    root_folder_name: String,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    state.drive.drain().await?;
    let result = async {
        let mut cfg = state
            .runtime
            .lock()
            .map_err(|e| e.to_string())?
            .as_ref()
            .ok_or("库尚未初始化")?
            .db
            .get_drive_config()?;
        cfg.client_id = client_id.trim().into();
        cfg.client_secret = client_secret.trim().into();
        cfg.root_folder_name = root_folder_name.trim().into();
        if cfg.root_folder_name.is_empty() {
            cfg.root_folder_name = "FolioVault".into()
        }
        let auth = crate::drive_sync::Authorization::new(&cfg)?;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|e| format!("绑定本地登录回调失败: {e}"))?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let redirect_uri = format!("http://127.0.0.1:{port}/callback");

        let auth_url = auth.url(&redirect_uri);
        app.opener()
            .open_url(&auth_url, None::<&str>)
            .map_err(|e| e.to_string())?;
        complete_oauth(
            &state,
            DriveClient::new(&*state)?,
            cfg,
            &auth,
            listener,
            redirect_uri,
        )
        .await
    }
    .await;
    if let Err(error) = &result {
        if let Ok(guard) = state.runtime.lock() {
            if let Some(rt) = guard.as_ref() {
                let _ = rt.db.append_sync_log("oauth", error, "error");
            }
        }
    } else if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    result
}

pub(crate) async fn complete_oauth(
    state: &AppState,
    client: DriveClient<'_>,
    mut cfg: DriveConfig,
    auth: &crate::drive_sync::Authorization,
    listener: tokio::net::TcpListener,
    redirect_uri: String,
) -> Result<LibrarySnapshot, String> {
    let previous = (cfg.account_email.clone(), cfg.root_folder_id.clone());
    auth.receive(listener, |code| async move {
        client
            .exchange_auth_code(&mut cfg, &code, &redirect_uri, &auth.verifier)
            .await
            .map_err(|e| format!("Google 登录失败：{e}"))?;
        let email = cfg.account_email.clone().ok_or("未获取到账号邮箱")?;
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;
        let reset = previous.1 != cfg.root_folder_id
            || (previous.0.is_some() && previous.0 != cfg.account_email);
        let snapshot = rt
            .db
            .commit_drive_config(&cfg, reset, || {
                rt.db
                    .append_sync_log("oauth", &format!("已连接 Google Drive ({email})"), "ok")?;
                snapshot_from_runtime(rt)
            })
            .map_err(|e| format!("保存登录状态失败：{e}"))?;
        Ok((snapshot, email))
    })
    .await
}

#[tauri::command]
pub async fn sync_drive_now(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    let (done, wait) = tokio::sync::oneshot::channel();
    enqueue(&app, DriveJob::Full(done))?;
    drop(_operation);
    wait.await.map_err(|e| e.to_string())??;
    state.read(snapshot_from_runtime)
}

async fn sync_items(
    state: &AppState,
    only: Option<std::collections::HashSet<String>>,
) -> Result<(), String> {
    let root = state.read(|rt| Ok(rt.root_path.clone()))?;
    // The queued job must not delay the local snapshot while reading its upload list.
    let (folders, assets, mut cfg, only) = tokio::task::spawn_blocking(move || {
        let db = VaultDb::open(&root.join(".folio/folio.db"))?;
        let cfg = db.get_drive_config()?;
        if !cfg.enabled {
            return Err("请先连接并启用 Google Drive 同步".to_string());
        }
        let assets = match &only {
            Some(paths) => db.assets_at(paths)?,
            None => db.list_assets()?,
        };
        Ok((db.list_folder_tree()?, assets, cfg, only))
    })
    .await
    .map_err(|e| e.to_string())??;
    let included = |path: &str| only.as_ref().is_none_or(|set| set.contains(path));
    let client = DriveClient::new(state)?;
    let mut flat_folders = Vec::new();
    flatten_folders(&folders, &mut flat_folders);
    for f in flat_folders {
        if included(&f.relative_path) && f.drive_folder_id.is_none() {
            if state.read(|rt| rt.db.get_folder_by_id(&f.id))?.is_none() {
                continue;
            }
            let did = client
                .ensure_nested_folder(&mut cfg, &f.relative_path)
                .await?;
            let present = state.read(|rt| {
                rt.db.batch(|| {
                    if rt.db.get_folder_by_id(&f.id)?.is_none() {
                        return Ok(false);
                    }
                    rt.db.set_folder_drive_id(&f.id, &did)?;
                    Ok(true)
                })
            })?;
            if !present && cfg.sync_deletions {
                client.delete_file(&mut cfg, &did).await?;
            }
        }
    }

    let mut uploaded = 0usize;
    let mut failed = 0usize;
    for a in assets {
        if included(&a.relative_path) && a.drive_file_id.is_none() {
            let folder_rel = Path::new(&a.relative_path)
                .parent()
                .map(normalize_rel_path)
                .unwrap_or_default();
            let still_here = state.read(|rt| rt.db.get_asset(&a.id))?;
            if still_here
                .as_ref()
                .is_none_or(|current| current.relative_path != a.relative_path)
            {
                continue;
            }
            let did = match client
                .upload_file(&mut cfg, Path::new(&a.abs_path), &a.name, &folder_rel, None)
                .await
            {
                Ok(id) => id,
                Err(err) => {
                    failed += 1;
                    state.read(|rt| {
                        rt.db.set_asset_drive_state(&a.id, None, "error")?;
                        rt.db.append_sync_log("upload", &err, "error")?;
                        Ok(())
                    })?;
                    continue;
                }
            };
            jobs::finish_upload(state, &client, &mut cfg, &a.id, &did).await?;
            uploaded += 1;
        }
    }

    state.read(|rt| rt.db.save_drive_config(&cfg))?;
    if failed > 0 {
        return Err(format!("已上传 {uploaded} 项，{failed} 项失败"));
    }
    state.read(|rt| {
        rt.db
            .append_sync_log("sync", &format!("同步完成（新增上传 {uploaded} 项）"), "ok")
    })?;
    Ok(())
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

#[tauri::command]
pub fn get_media_server_info(
    state: State<'_, AppState>,
) -> Result<crate::media_server::Info, String> {
    state.media.clone()
}

#[tauri::command]
pub async fn copy_image_to_clipboard(path: String) -> Result<(), String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        tauri::async_runtime::spawn_blocking(move || {
            let pixels = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
            arboard::Clipboard::new()
                .and_then(|mut clipboard| {
                    clipboard.set_image(arboard::ImageData {
                        width: pixels.width() as usize,
                        height: pixels.height() as usize,
                        bytes: pixels.into_raw().into(),
                    })
                })
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = path;
        Err("当前系统暂不支持复制图片，请使用复制文件".into())
    }
}

fn cache_settings(
    state: &AppState,
    update: impl FnOnce(&mut crate::thumbnails::Cache, &Path) -> std::io::Result<()>,
) -> Result<crate::thumbnails::Stats, String> {
    let mut guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard.as_mut().ok_or("库尚未初始化")?;
    let cache = rt.db.cache.as_mut().ok_or("未找到可写的缓存目录")?;
    update(cache, &rt.root_path).map_err(|e| e.to_string())?;
    cache.stats().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_thumbnail_cache(state: State<'_, AppState>) -> Result<crate::thumbnails::Stats, String> {
    cache_settings(&state, |_, _| Ok(()))
}

#[tauri::command]
pub fn clear_thumbnail_cache(
    state: State<'_, AppState>,
) -> Result<crate::thumbnails::Stats, String> {
    cache_settings(&state, |cache, _| cache.clear())
}

#[tauri::command]
pub fn change_thumbnail_cache(
    state: State<'_, AppState>,
    path: String,
    enabled: bool,
) -> Result<crate::thumbnails::Stats, String> {
    cache_settings(&state, |cache, root| {
        cache.change(root, Path::new(&path), enabled)
    })
}

#[tauri::command]
pub fn save_video_thumbnail_cache(
    state: State<'_, AppState>,
    asset_id: String,
    data_url: String,
) -> Result<bool, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    crate::thumbnails::save_frame(guard.as_ref().ok_or("库尚未初始化")?, &asset_id, &data_url)
}
