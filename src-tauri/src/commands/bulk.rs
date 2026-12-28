use super::*;
use crate::models::Asset;
use folio_core::{
    delete,
    import::{self, ImportMode},
};
use jobs::{enqueue, progress, DriveJob};
use std::collections::HashSet;

impl AppState {
    pub(super) fn read<T>(
        &self,
        f: impl FnOnce(&VaultRuntime) -> Result<T, String>,
    ) -> Result<T, String> {
        let guard = self.runtime.lock().map_err(|e| e.to_string())?;
        f(guard.as_ref().ok_or("库尚未初始化")?)
    }
    // A separate WAL connection keeps directory walks and cache cleanup off the UI connection.
    pub(super) async fn disk<T: Send + 'static>(
        &self,
        app: &AppHandle,
        phase: &'static str,
        run: impl FnOnce(&VaultRuntime, &AppHandle, AppConfig) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (root, cache, pause) = self.read(|rt| {
            Ok((
                rt.root_path.clone(),
                rt.db.cache.clone(),
                rt._watcher.as_ref().map(VaultWatcher::pause),
            ))
        })?;
        self.invalidate_media();
        let handle = app.clone();
        let result = tokio::task::spawn_blocking(move || {
            let _pause = pause;
            let mut db = VaultDb::open(&root.join(".folio/folio.db"))?;
            db.cache = cache;
            let rt = VaultRuntime {
                root_path: root,
                db,
                _watcher: None,
            };
            run(&rt, &handle, AppConfig::load(&config_path(&handle)?))
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
        self.invalidate_media();
        if result.is_err() {
            progress(app, phase, 0, 0);
            if phase != "scan" {
                let _ = app.emit("folio://fs-changed", ());
            }
        }
        result
    }
}

fn checked(root: &Path, path: &Path) -> Result<PathBuf, String> {
    let root = dunce::canonicalize(root).map_err(|e| e.to_string())?;
    let resolved = dunce::canonicalize(path).map_err(|e| e.to_string())?;
    if resolved == root
        || !resolved.starts_with(&root)
        || resolved.starts_with(root.join(".folio"))
        || path.is_symlink()
    {
        return Err("非法库路径".into());
    }
    Ok(resolved)
}

pub(super) async fn remove(
    state: &AppState,
    app: &AppHandle,
    ids: Vec<String>,
    folder: Option<String>,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    let drive = state
        .disk(app, "delete", move |rt, app, cfg| {
            let mut paths = vec![];
            let mut removed = Vec::<Asset>::new();
            let rel = if let Some(id) = folder {
                let rel = rt
                    .db
                    .get_folder_by_id(&id)?
                    .ok_or("文件夹不存在")?
                    .relative_path;
                let path = rt.root_path.join(&rel);
                if path.try_exists().map_err(|e| e.to_string())? {
                    paths.push(checked(&rt.root_path, &path)?)
                }
                Some(rel)
            } else {
                for id in ids.into_iter().collect::<HashSet<_>>() {
                    if let Some(a) = rt.db.get_asset(&id)? {
                        let path = Path::new(&a.abs_path);
                        if path.try_exists().map_err(|e| e.to_string())? {
                            if !path.is_file() {
                                return Err("文件类型已变化".into());
                            }
                            paths.push(checked(&rt.root_path, path)?);
                        }
                        removed.push(a);
                    }
                }
                None
            };
            progress(app, "delete", 0, paths.len());
            delete::delete_with_progress(&paths, cfg.local_delete_mode, |done| {
                progress(app, "delete", done, paths.len())
            })?;
            let drive = rt.db.batch(|| {
                let ids = if let Some(rel) = rel {
                    rt.db.delete_folder_by_prefix(&rel)?
                } else {
                    // An in-flight upload may have committed while the OS was recycling the file.
                    let mut remote = vec![];
                    for a in &removed {
                        if let Some(did) = rt.db.get_asset(&a.id)?.and_then(|a| a.drive_file_id) {
                            remote.push(did)
                        }
                    }
                    rt.db.delete_rows(&removed)?;
                    remote
                };
                rt.db
                    .append_sync_log("delete", &format!("本地已删除 {} 项", paths.len()), "ok")?;
                let cfg = rt.db.get_drive_config()?;
                Ok(if cfg.enabled && cfg.sync_deletions {
                    ids
                } else {
                    vec![]
                })
            })?;
            progress(app, "delete", paths.len(), paths.len());
            Ok(drive)
        })
        .await?;
    if !drive.is_empty() {
        enqueue(app, DriveJob::Delete(drive))?;
    }
    state.read(snapshot_from_runtime)
}

pub(super) async fn relocate(
    state: &AppState,
    app: &AppHandle,
    ids: Vec<String>,
    folder: String,
) -> Result<LibrarySnapshot, String> {
    let _operation = state.operations.lock().await;
    let moved = state
        .disk(app, "move", move |rt, app, _| {
            let dir = if folder.is_empty() {
                rt.root_path.clone()
            } else {
                checked(
                    &rt.root_path,
                    &rt.root_path.join(
                        rt.db
                            .get_folder_by_id(&folder)?
                            .ok_or("目标文件夹不存在")?
                            .relative_path,
                    ),
                )?
            };
            let mut reserved = HashSet::new();
            let mut moved = vec![];
            let mut jobs = vec![];
            for id in ids.into_iter().collect::<HashSet<_>>() {
                let Some(a) = rt.db.get_asset(&id)? else {
                    continue;
                };
                if a.folder_id == folder {
                    continue;
                }
                let src = checked(&rt.root_path, Path::new(&a.abs_path))?;
                if !src.is_file() {
                    return Err("文件类型已变化".into());
                }
                let dst = import::unique_dest_path(
                    &dir,
                    src.file_name().unwrap().to_string_lossy().as_ref(),
                    &mut reserved,
                );
                jobs.push((src, dst));
                moved.push(id);
            }
            import::transfer_all(&jobs, ImportMode::Move, |mut p| {
                p.phase = "move";
                let _ = app.emit("folio://job-progress", p);
            })?;
            let root = dunce::canonicalize(&rt.root_path).map_err(|e| e.to_string())?;
            let enabled = rt.db.get_drive_config()?.enabled;
            rt.db.batch(|| {
                for (id, (_, dst)) in moved.iter().zip(&jobs) {
                    let rel =
                        normalize_rel_path(dst.strip_prefix(&root).map_err(|e| e.to_string())?);
                    rt.db
                        .update_asset_location(id, &folder, &rel, &dst.to_string_lossy())?;
                    if enabled {
                        rt.db.set_asset_drive_state(id, None, "syncing")?;
                    }
                }
                rt.db
                    .append_sync_log("move", &format!("移动 {} 项", jobs.len()), "ok")?;
                Ok(())
            })?;
            Ok(if enabled { moved } else { vec![] })
        })
        .await?;
    if !moved.is_empty() {
        enqueue(app, DriveJob::Relocate(moved))?;
    }
    state.read(snapshot_from_runtime)
}
