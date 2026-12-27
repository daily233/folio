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
    // Serialize Drive writes and vault changes across network awaits.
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
    Ok((rt, snap))
}

#[tauri::command]
pub fn get_storage_settings(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<serde_json::Value, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    let rt = guard.as_ref().ok_or("库尚未初始化")?;
    Ok(
        serde_json::json!({"vaultRoot":rt.root_path,"defaultVaultRoot":default_vault_root(),"recentVaults":AppConfig::load(&config_path(&app)?).recent_vaults}),
    )
}

#[tauri::command]
pub async fn init_library(
    app: AppHandle,
    state: State<'_, AppState>,
    root_path: Option<String>,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    let path = config_path(&app)?;
    let cfg = AppConfig::load(&path);
    let mut guard = state.runtime.lock().map_err(|e| e.to_string())?;
    state.invalidate_media();
    let (rt, snap) = if let Some(input) = root_path.filter(|s| !s.trim().is_empty()) {
        let pair = load_runtime(&app, PathBuf::from(input), None)?;
        AppConfig::load(&path).select(&path, &pair.0.root_path)
            .map_err(|e| e.to_string())?;
        pair
    } else {
        cfg.vault_root
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_dir())
            .and_then(|root| load_runtime(&app, root, None).ok())
            .map(Ok)
            .unwrap_or_else(|| load_runtime(&app, default_vault_root(), None))?
    };
    *guard = Some(rt);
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
    let path = config_path(&app)?;
    let mut guard = state.runtime.lock().map_err(|e| e.to_string())?;
    state.invalidate_media();
    let old = guard.as_ref().ok_or("库尚未初始化")?.root_path.clone();
    let new = storage::target(&old, &target_path, migrate_existing)?;
    if guard.as_ref().and_then(|rt| rt.db.cache.as_ref()).is_some_and(|cache| {
        new.starts_with(cache.dir()) || cache.dir().starts_with(&new)
    }) {
        return Err("请选择与缩略图缓存分离的资产库目录".into());
    }
    if migrate_existing {
        drop(guard.take())
    }
    let result = (|| {
        if migrate_existing {
            storage::copy_tree(&old, &new).map_err(|e| e.to_string())?
        }
        let (rt, snap) =
            load_runtime(&app, new.clone(), migrate_existing.then_some(old.as_path()))?;
        let mut cfg = AppConfig::load(&path);
        cfg.remember(&old);
        cfg.select(&path, &new).map_err(|e| e.to_string())?;
        *guard = Some(rt);
        Ok(snap)
    })();
    if guard.is_none() {
        *guard = Some(load_runtime(&app, old, None)?.0)
    }
    result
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
    state.invalidate_media();
    let rt = guard.as_ref().ok_or_else(|| "库尚未初始化".to_string())?;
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
    let _operation = state.operations.lock().await;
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

        let disk_path = rt
            .root_path
            .join(rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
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
        let client = DriveClient::new(&state)?;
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
    get_library(state.clone())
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
    let _operation = state.operations.lock().await;
    let (rel_path, drive_ids, mut drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        state.invalidate_media();
        let rt = guard.as_ref().ok_or("库尚未初始化")?;
        let folder = rt
            .db
            .get_folder_by_id(&folder_id)?
            .ok_or_else(|| "文件夹不存在".to_string())?;
        let disk_path = rt.root_path.join(
            folder
                .relative_path
                .replace('/', std::path::MAIN_SEPARATOR_STR),
        );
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
        let client = DriveClient::new(&state)?;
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
    get_library(state.clone())
}

#[tauri::command]
pub async fn move_assets_to_folder(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_ids: Vec<String>,
    target_folder_id: String,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    let (moved_drive_items, target_rel_folder, mut drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        state.invalidate_media();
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
        let client = DriveClient::new(&state)?;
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
    get_library(state.clone())
}

#[tauri::command]
pub async fn update_asset_meta(
    state: State<'_, AppState>,
    payload: UpdateAssetMetaPayload,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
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
                state.invalidate_media();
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
            let client = DriveClient::new(&state)?;
            let _ = client.rename_file(&mut drive_cfg, &did, &new_name).await;
        }
    }

    get_library(state.clone())
}

pub(crate) fn delete_local_assets(
    rt: &VaultRuntime,
    ids: &[String],
) -> Result<(Vec<String>, Vec<String>), String> {
    let mut drive_ids = Vec::new();
    let mut names = Vec::new();
    let mut removed = Vec::new();
    for id in ids {
        let Some(asset) = rt.db.get_asset(id)? else {
            continue;
        };
        let p = PathBuf::from(&asset.abs_path);
        if p.exists() {
            std::fs::remove_file(&p).map_err(|e| format!("删除文件失败：{e}"))?;
        }
        removed.push(asset);
    }
    rt.db.delete_rows(&removed)?;
    for asset in removed {
        names.push(asset.name);
        if let Some(did) = asset.drive_file_id {
            drive_ids.push(did);
        }
    }
    Ok((drive_ids, names))
}

#[tauri::command]
pub async fn delete_assets(
    app: AppHandle,
    state: State<'_, AppState>,
    asset_ids: Vec<String>,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    let (removed_drive_ids, names, mut drive_cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        state.invalidate_media();
        let rt = guard.as_ref().ok_or("库尚未初始化")?;

        let (drive_ids, names) = delete_local_assets(rt, &asset_ids)?;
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
        let client = DriveClient::new(&state)?;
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
    get_library(state.clone())
}

#[derive(Default)]
struct Imported {
    paths: std::collections::HashSet<String>,
    files: usize,
}

fn import_tree(
    root: &Path,
    target: &Path,
    paths: Vec<String>,
    cache: Option<&Path>,
) -> Result<Imported, String> {
    use std::fs;
    let root = dunce::canonicalize(root).map_err(|e| e.to_string())?;
    let target = dunce::canonicalize(target).map_err(|e| e.to_string())?;
    if !target.starts_with(&root) {
        return Err("目标目录不在库内".into());
    }
    let mut imported = Imported::default();
    for path in paths {
        if Path::new(&path).is_symlink() {
            continue;
        }
        let src = dunce::canonicalize(path).map_err(|e| e.to_string())?;
        if src.starts_with(&root) || root.starts_with(&src) {
            continue;
        }
        let Some(name) = src.file_name() else {
            continue;
        };
        let dest = unique_dest_path(&target, &name.to_string_lossy());
        let entries = walkdir::WalkDir::new(&src).into_iter().filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !name.starts_with('.') && name != "Thumbs.db" && !e.path_is_symlink()
                && !cache.is_some_and(|dir| e.path().starts_with(dir))
        });
        for item in entries {
            let entry = item.map_err(|e| e.to_string())?;
            let source = entry.path();
            let dst = if entry.depth() == 0 {
                dest.clone()
            } else {
                dest.join(source.strip_prefix(&src).map_err(|e| e.to_string())?)
            };
            if entry.file_type().is_dir() {
                fs::create_dir(&dst).map_err(|e| e.to_string())?;
            } else if entry.file_type().is_file() {
                let mut input = fs::File::open(source).map_err(|e| e.to_string())?;
                // Publish only complete files. A failed copy drops its hidden temporary file.
                let mut out =
                    tempfile::NamedTempFile::new_in(&target).map_err(|e| e.to_string())?;
                std::io::copy(&mut input, &mut out).map_err(|e| e.to_string())?;
                out.persist_noclobber(&dst).map_err(|e| e.to_string())?;
                imported.files += 1;
            } else {
                continue;
            }
            imported.paths.insert(normalize_rel_path(
                dst.strip_prefix(&root).map_err(|e| e.to_string())?,
            ));
        }
    }
    Ok(imported)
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
    let (copied, enabled) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        state.invalidate_media();
        let rt = guard.as_ref().ok_or("库尚未初始化")?;
        let target = match target_folder_id {
            Some(id) => rt.root_path.join(
                rt.db
                    .get_folder_by_id(&id)?
                    .ok_or("目标目录不存在")?
                    .relative_path,
            ),
            None => rt.root_path.clone(),
        };
        let copied = import_tree(&rt.root_path, &target, paths, rt.db.cache.as_ref().map(|c| c.dir()))?;
        if copied.paths.is_empty() {
            return Ok(ImportResult {
                snapshot: snapshot_from_runtime(rt)?,
                files: 0,
                directories: 0,
                pending: false,
            });
        }
        scan_vault(&rt.root_path, &rt.db)?;
        rt.db.append_sync_log(
            "import",
            &format!(
                "导入 {} 个文件，{} 个目录",
                copied.files,
                copied.paths.len() - copied.files
            ),
            "ok",
        )?;
        (copied, rt.db.get_drive_config()?.enabled)
    };
    let mut pending = false;
    if enabled {
        if let Err(error) = sync_items(&state, Some(&copied.paths)).await {
            pending = true;
            let guard = state.runtime.lock().map_err(|e| e.to_string())?;
            guard
                .as_ref()
                .ok_or("库尚未初始化")?
                .db
                .append_sync_log("import", &error, "error")?;
        }
    }
    let _ = app.emit("folio://sync-updated", ());
    Ok(ImportResult {
        snapshot: get_library(state.clone())?,
        files: copied.files,
        directories: copied.paths.len() - copied.files,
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
            DriveClient::new(&state)?,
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
    sync_items(&state, None).await?;
    let _ = app.emit("folio://sync-updated", ());
    get_library(state.clone())
}

async fn sync_items(
    state: &AppState,
    only: Option<&std::collections::HashSet<String>>,
) -> Result<(), String> {
    let included = |path: &str| only.is_none_or(|set| set.contains(path));
    let (folders, assets, mut cfg) = {
        let guard = state.runtime.lock().map_err(|e| e.to_string())?;
        let rt = guard.as_ref().ok_or("库尚未初始化")?;
        let cfg = rt.db.get_drive_config()?;
        if !cfg.enabled {
            return Err("请先连接并启用 Google Drive 同步".to_string());
        }
        (rt.db.list_folder_tree()?, rt.db.list_assets()?, cfg)
    };

    let client = DriveClient::new(state)?;
    let mut flat_folders = Vec::new();
    flatten_folders(&folders, &mut flat_folders);
    for f in flat_folders {
        if included(&f.relative_path) && f.drive_folder_id.is_none() {
            let did = client
                .ensure_nested_folder(&mut cfg, &f.relative_path)
                .await?;
            let guard = state.runtime.lock().map_err(|e| e.to_string())?;
            guard
                .as_ref()
                .ok_or("库尚未初始化")?
                .db
                .set_folder_drive_id(&f.id, &did)?;
        }
    }

    let mut uploaded = 0usize;
    for a in assets {
        if included(&a.relative_path) && a.drive_file_id.is_none() {
            let folder_rel = Path::new(&a.relative_path)
                .parent()
                .map(normalize_rel_path)
                .unwrap_or_default();
            let did = client
                .upload_file(&mut cfg, Path::new(&a.abs_path), &a.name, &folder_rel, None)
                .await?;
            let guard = state.runtime.lock().map_err(|e| e.to_string())?;
            guard
                .as_ref()
                .ok_or("库尚未初始化")?
                .db
                .set_asset_drive_state(&a.id, Some(&did), "synced")?;
            uploaded += 1;
        }
    }

    if let Ok(guard) = state.runtime.lock() {
        if let Some(rt) = guard.as_ref() {
            let _ = rt.db.save_drive_config(&cfg);
            let _ = rt.db.append_sync_log(
                "sync",
                &format!("同步完成（新增上传 {} 项）", uploaded),
                "ok",
            );
        }
    }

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

#[tauri::command]
pub fn get_media_server_info(state: State<'_, AppState>) -> Result<crate::media_server::Info, String> {
    state.media.clone()
}

#[tauri::command]
pub async fn copy_image_to_clipboard(path: String) -> Result<(), String> {
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    {
        tauri::async_runtime::spawn_blocking(move || {
            let pixels = image::open(path).map_err(|e| e.to_string())?.to_rgba8();
            arboard::Clipboard::new()
                .and_then(|mut clipboard| clipboard.set_image(arboard::ImageData {
                    width: pixels.width() as usize,
                    height: pixels.height() as usize,
                    bytes: pixels.into_raw().into(),
                }))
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
pub fn clear_thumbnail_cache(state: State<'_, AppState>) -> Result<crate::thumbnails::Stats, String> {
    cache_settings(&state, |cache, _| cache.clear())
}

#[tauri::command]
pub fn change_thumbnail_cache(
    state: State<'_, AppState>,
    path: String,
    enabled: bool,
) -> Result<crate::thumbnails::Stats, String> {
    cache_settings(&state, |cache, root| cache.change(root, Path::new(&path), enabled))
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
