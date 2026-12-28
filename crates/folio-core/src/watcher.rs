use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::Duration;

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

#[derive(Default, Clone)]
struct Pause(Arc<AtomicUsize>);

pub struct WatcherPauseGuard(Pause);

impl Pause {
    fn guard(&self) -> WatcherPauseGuard {
        self.0.fetch_add(1, Ordering::AcqRel);
        WatcherPauseGuard(self.clone())
    }
    fn active(&self) -> bool {
        self.0.load(Ordering::Acquire) > 0
    }
}

impl Drop for WatcherPauseGuard {
    fn drop(&mut self) {
        let pause = self.0.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            pause.0.fetch_sub(1, Ordering::AcqRel);
        });
    }
}

#[derive(Default, Debug)]
pub struct Changes {
    paths: std::collections::HashSet<PathBuf>,
    renames: Vec<(PathBuf, PathBuf)>,
}

pub struct VaultWatcher {
    pause: Pause,
    _watcher: RecommendedWatcher,
}

impl VaultWatcher {
    pub fn pause(&self) -> WatcherPauseGuard {
        self.pause.guard()
    }
    pub fn start(root: PathBuf, emit: impl Fn(Changes) + Send + 'static) -> Result<Self, String> {
        let pause = Pause::default();

        let receiver = pause.clone();
        let (tx, rx) = channel::<notify::Result<Event>>();
        let mut watcher = RecommendedWatcher::new(
            move |res: notify::Result<Event>| {
                if let Ok(e) = &res {
                    if e.kind.is_access()
                        || (!e.paths.is_empty()
                            && e.paths
                                .iter()
                                .all(|p| p.components().any(|c| c.as_os_str() == ".folio")))
                    {
                        return;
                    }
                }
                let _ = tx.send(res);
            },
            Config::default(),
        )
        .map_err(|e| format!("watcher init: {e}"))?;

        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|e| format!("watch root: {e}"))?;

        std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut batch = Changes::default();
                let paths = &mut batch.paths;
                let mut next = first;
                loop {
                    match next {
                        Ok(e) if e.need_rescan() => {
                            paths.insert(root.clone());
                        }
                        Ok(e) if !e.kind.is_access() => {
                            if matches!(
                                e.kind,
                                notify::EventKind::Modify(notify::event::ModifyKind::Name(
                                    notify::event::RenameMode::Both
                                ))
                            ) && e.paths.len() == 2
                            {
                                batch.renames.push((e.paths[0].clone(), e.paths[1].clone()));
                            }
                            paths.extend(
                                e.paths
                                    .into_iter()
                                    .filter(|p| !p.components().any(|c| c.as_os_str() == ".folio")),
                            );
                        }
                        Err(_) => {
                            paths.insert(root.clone());
                        }
                        _ => {}
                    }
                    match rx.recv_timeout(Duration::from_millis(400)) {
                        Ok(e) => next = e,
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                        Err(_) if receiver.active() => {
                            while receiver.active() {
                                std::thread::sleep(Duration::from_millis(50));
                            }
                            break;
                        }
                        Err(_) => break,
                    }
                }
                if !paths.is_empty() {
                    emit(batch)
                }
            }
        });

        Ok(Self {
            pause,
            _watcher: watcher,
        })
    }
}

#[test]
fn nested_pause() {
    let pause = Pause::default();
    let a = pause.guard();
    let b = pause.guard();
    assert_eq!(pause.0.load(Ordering::Acquire), 2);
    drop(a);
    drop(b);
    assert!(pause.active());
    for _ in 0..100 {
        if !pause.active() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("pause never released")
}

/// Ordinary file notifications touch only their own rows. Directory changes and
/// overflow need a full reconciliation to account for unreported descendants.
pub fn apply(
    root: &std::path::Path,
    db: &crate::db::VaultDb,
    batch: Changes,
    mirror: &mut crate::drive::Mirror,
) -> Result<(), String> {
    use crate::scanner::{normalize_rel_path, scan_import, scan_vault};
    let mut existing = std::collections::HashSet::new();
    let mut missing = std::collections::HashSet::new();
    let mut full = false;
    for path in batch.paths {
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        if rel.components().any(|part|!matches!(part,std::path::Component::Normal(n) if !n.to_string_lossy().starts_with('.'))){continue}
        if path == root || path.is_dir() {
            full = true;
            continue;
        }
        let key = normalize_rel_path(rel);
        if path.is_file() && !path.is_symlink() {
            if !path
                .canonicalize()
                .map_err(|e| e.to_string())?
                .starts_with(root.canonicalize().map_err(|e| e.to_string())?)
            {
                continue;
            }
            existing.insert(key);
        } else if !path.try_exists().map_err(|e| e.to_string())? {
            missing.insert(key);
        }
    }
    // Only trust explicit rename pairs. Similar file sizes are not an identity.
    for (from, to) in batch.renames {
        let (Ok(old), Ok(new)) = (from.strip_prefix(root), to.strip_prefix(root)) else {
            continue;
        };
        let (old, new) = (normalize_rel_path(old), normalize_rel_path(new));
        if !missing.contains(&old)
            || !existing.contains(&new)
            || !db.assets_at(&[new.clone()].into())?.is_empty()
        {
            continue;
        }
        let Some(asset) = db.assets_at(&[old.clone()].into())?.pop() else {
            continue;
        };
        let folder = if let Some((parent, _)) = new.rsplit_once('/') {
            let mut nodes = db.list_folder_tree()?;
            let mut found = None;
            while let Some(f) = nodes.pop() {
                if f.relative_path == parent {
                    found = Some(f.id);
                    break;
                }
                nodes.extend(f.children);
            }
            let Some(id) = found else { continue };
            id
        } else {
            String::new()
        };
        db.update_asset_location(&asset.id, &folder, &new, &to.to_string_lossy())?;
        missing.remove(&old);
        mirror.moved.push(asset.id);
    }
    let removed = db.assets_at(&missing)?;
    if removed.len() != missing.len() {
        full = true;
    }
    let before = db.assets_at(&existing)?;
    if full {
        scan_vault(root, db)?;
    } else {
        if !existing.is_empty() {
            scan_import(root, db, &existing)?;
        }
        db.delete_rows(&removed)?;
    }
    for old in removed {
        if db.get_asset(&old.id)?.is_none() {
            mirror.removed.extend(old.drive_file_id);
        }
    }
    for old in before {
        if let Some(a) = db.get_asset(&old.id)? {
            if a.drive_file_id.is_some()
                && (a.modified_at != old.modified_at || a.size_bytes != old.size_bytes)
            {
                db.set_asset_drive_state(&a.id, None, "modified")?;
                mirror.changed.push(a.id);
            }
        }
    }
    Ok(())
}

#[test]
fn external_file_lifecycle() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    std::fs::create_dir(root.join(".folio")).unwrap();
    let db = crate::db::VaultDb::open(&root.join(".folio/folio.db")).unwrap();
    let a = root.join("a.txt");
    let b = root.join("b.txt");
    let mut job = crate::drive::Mirror::default();
    std::fs::write(&a, "first").unwrap();
    apply(
        root,
        &db,
        Changes {
            paths: [a.clone()].into(),
            ..Default::default()
        },
        &mut job,
    )
    .unwrap();
    let id = db.list_assets().unwrap()[0].id.clone();
    db.set_asset_drive_state(&id, Some("remote"), "synced")
        .unwrap();
    std::fs::rename(&a, &b).unwrap();
    apply(
        root,
        &db,
        Changes {
            paths: [a.clone(), b.clone()].into(),
            renames: vec![(a, b.clone())],
        },
        &mut job,
    )
    .unwrap();
    assert_eq!(job.moved, vec![id.clone()]);
    assert_eq!(db.get_asset(&id).unwrap().unwrap().name, "b.txt");
    std::fs::write(&b, "updated").unwrap();
    apply(
        root,
        &db,
        Changes {
            paths: [b.clone()].into(),
            ..Default::default()
        },
        &mut job,
    )
    .unwrap();
    assert_eq!(job.changed, vec![id]);
    std::fs::remove_file(&b).unwrap();
    apply(
        root,
        &db,
        Changes {
            paths: [b].into(),
            ..Default::default()
        },
        &mut job,
    )
    .unwrap();
    assert_eq!(job.removed, vec!["remote"]);
    assert!(db.list_assets().unwrap().is_empty());
}
