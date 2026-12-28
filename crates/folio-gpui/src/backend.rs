use crate::search::Index;
use anyhow::{Result, anyhow, ensure};
use folio_core::{
    db::VaultDb,
    delete::{self, LocalDeleteMode},
    enrichment,
    import::{self, ImportMode, ImportProgress},
    models::{Asset, FolderNode},
    scanner,
};
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver, Sender},
    },
};

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Modes(pub ImportMode, pub LocalDeleteMode);

fn read(path: &Path) -> Result<Value> {
    match fs::read(path) {
        Ok(data) => {
            let v: Value = serde_json::from_slice(&data)?;
            ensure!(v.is_object(), "无效配置");
            Ok(v)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(e.into()),
    }
}
fn root_of(v: &Value) -> Option<PathBuf> {
    ["vault_root", "vaultRoot"]
        .iter()
        .find_map(|k| v[*k].as_str().filter(|p| !p.is_empty()).map(PathBuf::from))
}
fn modes(v: &Value) -> Modes {
    Modes(
        serde_json::from_value(v["importMode"].clone()).unwrap_or_default(),
        serde_json::from_value(v["localDeleteMode"].clone()).unwrap_or_default(),
    )
}
fn save(path: &Path, root: &Path, m: Modes) -> Result<()> {
    write_settings(path, root, m, None, false)
}
fn write_settings(
    path: &Path,
    root: &Path,
    m: Modes,
    cloud: Option<bool>,
    switch: bool,
) -> Result<()> {
    let mut v = read(path)?;
    if let Some(on) = cloud {
        v["cloudFirstIngest"] = json!(on);
    }
    ensure!(
        switch || root_of(&v).is_none_or(|r| r == root),
        "资产库已切换，请重启"
    );
    let mut recent = v["recent_vaults"]
        .as_array()
        .or_else(|| v["recentVaults"].as_array())
        .cloned()
        .unwrap_or_default();
    let value = json!(root);
    recent.retain(|p| *p != value);
    recent.insert(0, value.clone());
    recent.truncate(8);
    for key in ["vault_root", "vaultRoot"] {
        v[key] = value.clone();
    }
    for key in ["recent_vaults", "recentVaults"] {
        v[key] = json!(recent);
    }
    v["importMode"] = json!(m.0);
    v["localDeleteMode"] = json!(m.1);
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&tmp, &v)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
pub enum Command {
    Switch(PathBuf),
    Cloud(bool),
    RemoveFolder(String),
    Meta(String, Option<Vec<String>>, Option<String>, Option<u8>),
    Relocate(String, Option<String>, Option<String>),
    Scan,
    Import(String, Vec<String>, ImportMode),
    Delete(HashSet<String>, LocalDeleteMode),
    Pin(String, bool),
    Folder(String),
    Settings(Modes),
}
pub struct Library {
    pub root: PathBuf,
    pub assets: Vec<Arc<Asset>>,
    pub folders: Vec<FolderNode>,
    pub index: Vec<Index>,
}
pub enum Event {
    Data(Library),
    Settings(Modes),
    Progress(String, usize, usize),
    Error(String),
    Idle,
}
pub fn start() -> (Sender<Command>, Receiver<Event>) {
    let (tx, rx) = mpsc::channel();
    let (out, events) = mpsc::channel();
    std::thread::spawn(move || {
        if let Err(e) = worker(rx, &out) {
            let _ = out.send(Event::Error(e.to_string()));
        }
    });
    (tx, events)
}
fn worker(rx: Receiver<Command>, out: &Sender<Event>) -> Result<()> {
    let path = dirs::config_dir()
        .ok_or_else(|| anyhow!("配置目录不可用"))?
        .join("com.daily233.folio/app_config.json");
    run(path, rx, out)
}
fn run(path: PathBuf, rx: Receiver<Command>, out: &Sender<Event>) -> Result<()> {
    loop {
        if !session(&path, &rx, out)? {
            return Ok(());
        }
    }
}
fn session(path: &Path, rx: &Receiver<Command>, out: &Sender<Event>) -> Result<bool> {
    let v = read(path)?;
    let root = root_of(&v)
        .or_else(|| {
            dirs::document_dir()
                .or_else(|| dirs::home_dir().map(|p| p.join("Documents")))
                .map(|p| p.join("FolioVault"))
        })
        .ok_or_else(|| anyhow!("缺少文档目录"))?;
    let mut m = modes(&v);
    ensure!(root.is_absolute(), "库路径必须为绝对路径");
    fs::create_dir_all(root.join(".folio"))?;
    let db = VaultDb::open(&root.join(".folio/folio.db")).map_err(anyhow::Error::msg)?;
    if root_of(&v).is_none() || v["vault_root"].is_null() {
        save(&path, &root, m)?;
    }
    let _ = out.send(Event::Settings(m));
    let report = |p: ImportProgress| {
        let _ = out.send(Event::Progress(
            match p.phase {
                "import" => "导入",
                "enrichment" => "提取元数据",
                other => other,
            }
            .into(),
            p.done,
            p.total,
        ));
    };
    let snapshot = || -> Result<Vec<Asset>, String> {
        let mut items = db.list_assets()?;
        items.sort_by_key(|a| !a.pinned);
        let pending = enrichment::pending(&db, &items)?;
        let index = items
            .iter()
            .map(|a| Index::new(&a.name, &a.note, &a.tags))
            .collect();
        let _ = out.send(Event::Data(Library {
            root: root.clone(),
            assets: items.into_iter().map(Arc::new).collect(),
            folders: db.list_folder_tree()?,
            index,
        }));
        Ok(pending)
    };
    // Keep a single writer. Yield between metadata batches so a large vault
    // cannot hold interactive imports, pins and deletes behind the full scan.
    let mut commands = std::iter::once(Command::Scan).chain(rx);
    let mut queued = None;
    while let Some(cmd) = queued.take().or_else(|| commands.next()) {
        if let Command::Switch(next) = cmd {
            let result = (|| -> Result<()> {
                ensure!(
                    next.is_dir() && next.is_absolute() && !next.ends_with(".folio"),
                    "无效目录"
                );
                VaultDb::open(&next.join(".folio/folio.db")).map_err(anyhow::Error::msg)?;
                write_settings(path, &next, m, None, true)
            })();
            match result {
                Ok(()) => return Ok(true),
                Err(e) => {
                    let _ = out.send(Event::Error(e.to_string()));
                    continue;
                }
            }
        }
        // If a batch partially succeeds, reconcile disk and index before reporting the failure.
        let reconcile = matches!(cmd, Command::Import(..) | Command::Delete(..));
        let result = (|| -> Result<(), String> {
            match cmd {
                Command::Switch(_) => unreachable!(),
                Command::Cloud(enabled) => write_settings(path, &root, m, Some(enabled), false)
                    .map_err(|e| e.to_string())?,
                Command::Meta(id, tags, note, rating) => db.update_asset_meta(
                    &id,
                    None,
                    None,
                    None,
                    tags.as_deref(),
                    note.as_deref(),
                    rating,
                    None,
                )?,
                Command::RemoveFolder(rel) => {
                    validate_relative(&rel)?;
                    let dir = root.join(&rel);
                    if rel.is_empty()
                        || dir.is_symlink()
                        || !dir.is_dir()
                        || !dir
                            .canonicalize()
                            .map_err(|e| e.to_string())?
                            .starts_with(root.canonicalize().map_err(|e| e.to_string())?)
                    {
                        return Err("目录无效".into());
                    }
                    delete::delete_all(&[dir], LocalDeleteMode::Trash)?;
                    scanner::scan_vault(&root, &db)?;
                }
                Command::Relocate(id, name, folder) => {
                    let asset = db.get_asset(&id)?.ok_or("文件已移除")?;
                    let from = checked_paths(&root, std::slice::from_ref(&asset))
                        .map_err(|e| e.to_string())?
                        .remove(0);
                    let folder = folder.unwrap_or(asset.folder_id);
                    let rel = if folder.is_empty() {
                        String::new()
                    } else {
                        db.get_folder_by_id(&folder)?
                            .ok_or("目录已移除")?
                            .relative_path
                    };
                    validate_relative(&rel)?;
                    let name = name.unwrap_or(asset.name);
                    validate_relative(&name)?;
                    if name.is_empty()
                        || name.contains(['/', '\\', ':'])
                        || name.ends_with([' ', '.'])
                    {
                        return Err("文件名无效".into());
                    }
                    let dir = root.join(&rel);
                    let base = root.canonicalize().map_err(|e| e.to_string())?;
                    let parent = dir.canonicalize().map_err(|e| e.to_string())?;
                    if !parent.starts_with(&base) || parent.starts_with(base.join(".folio")) {
                        return Err("目录越界".into());
                    }
                    let to = dir.join(&name);
                    if from != to {
                        if to.symlink_metadata().is_ok() {
                            return Err("同名文件已存在".into());
                        }
                        fs::rename(&from, &to).map_err(|e| e.to_string())?;
                        let relative = if rel.is_empty() {
                            name
                        } else {
                            format!("{rel}/{name}")
                        };
                        if let Err(e) =
                            db.update_asset_location(&id, &folder, &relative, &to.to_string_lossy())
                        {
                            fs::rename(to, from).map_err(|e| e.to_string())?;
                            return Err(e);
                        }
                    }
                }
                Command::Scan => {
                    scanner::scan_vault(&root, &db)?;
                }
                Command::Settings(next) => {
                    let saved = save(&path, &root, next);
                    if saved.is_ok() {
                        m = next;
                    }
                    let _ = out.send(Event::Settings(m));
                    saved.map_err(|e| e.to_string())?;
                }
                Command::Folder(rel) => {
                    validate_relative(&rel)?;
                    let parent = root.join(rel).canonicalize().map_err(|e| e.to_string())?;
                    if !parent.starts_with(root.canonicalize().map_err(|e| e.to_string())?) {
                        return Err("目录越界".into());
                    }
                    let dest = import::unique_dest_path(&parent, "新建文件夹", &mut HashSet::new());
                    fs::create_dir(dest).map_err(|e| e.to_string())?;
                    scanner::scan_vault(&root, &db)?;
                }
                Command::Import(rel, paths, mode) => {
                    validate_relative(&rel)?;
                    let added =
                        import::import_tree(&root, &root.join(rel), paths, None, mode, report)?;
                    scanner::scan_import(&root, &db, &added.paths)?;
                }
                Command::Pin(id, pin) => {
                    db.update_asset_meta(&id, None, None, None, None, None, None, Some(pin))?
                }
                Command::Delete(ids, mode) => {
                    let items = db
                        .list_assets()?
                        .into_iter()
                        .filter(|a| ids.contains(&a.id))
                        .collect::<Vec<_>>();
                    let paths = checked_paths(&root, &items).map_err(|e| e.to_string())?;
                    let _ = out.send(Event::Progress("删除".into(), 0, paths.len()));
                    delete::delete_with_progress(&paths, mode, |done| {
                        let _ = out.send(Event::Progress("删除".into(), done, paths.len()));
                    })?;
                    db.delete_rows(&items)?;
                }
            }
            let mut pending = snapshot()?;
            if !pending.is_empty() {
                let total = pending.len();
                let mut completed = 0;
                for batch in pending.chunks_mut(48) {
                    match rx.try_recv() {
                        Ok(cmd) => {
                            queued = Some(cmd);
                            return Ok(());
                        }
                        Err(mpsc::TryRecvError::Disconnected) => return Ok(()),
                        Err(mpsc::TryRecvError::Empty) => {}
                    }
                    enrichment::enrich(&db, batch, |mut p| {
                        p.done += completed;
                        p.total = total;
                        report(p);
                    })?;
                    completed += batch.len();
                }
                snapshot()?;
            }
            Ok(())
        })();
        if let Err(e) = result {
            if reconcile && scanner::scan_vault(&root, &db).is_ok() {
                let _ = snapshot();
            }
            let _ = out.send(Event::Error(e));
        } else if queued.is_none() {
            let _ = out.send(Event::Idle);
        }
    }
    Ok(false)
}

fn validate_relative(rel: &str) -> Result<(), String> {
    if Path::new(rel).components().any(
        |c| !matches!(c,std::path::Component::Normal(n) if !n.to_string_lossy().starts_with('.')),
    ) {
        return Err("无效文件夹".into());
    }
    Ok(())
}

fn checked_paths(root: &Path, items: &[Asset]) -> Result<Vec<PathBuf>> {
    let base = root.canonicalize()?;
    items
        .iter()
        .map(|a| {
            validate_relative(&a.relative_path).map_err(anyhow::Error::msg)?;
            let path = root.join(&a.relative_path);
            let resolved = path.canonicalize()?;
            ensure!(
                resolved.starts_with(&base)
                    && !resolved.starts_with(base.join(".folio"))
                    && resolved.is_file()
                    && !path.is_symlink()
                    && resolved == Path::new(&a.abs_path).canonicalize()?,
                "文件已变更，请刷新"
            );
            Ok(path)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("app_config.json");
        fs::write(
            &p,
            r#"{"vaultRoot":"demo","recentVaults":["other"],"future":12}"#,
        )
        .unwrap();
        let root = root_of(&read(&p).unwrap()).unwrap();
        let m = Modes(ImportMode::Move, LocalDeleteMode::Permanent);
        save(&p, &root, m).unwrap();
        let v = read(&p).unwrap();
        assert_eq!(modes(&v), m);
        assert_eq!(v["vault_root"], "demo");
        assert_eq!(v["recent_vaults"], json!(["demo", "other"]));
        assert_eq!(v["future"], 12);
    }
    #[test]
    fn worker_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("app_config.json");
        let root = tmp.path().join("vault");
        let src = tmp.path().join("素材");
        fs::create_dir_all(src.join("深层")).unwrap();
        let source = src.join("深层/图.png");
        image::RgbImage::from_pixel(5, 5, image::Rgb([10, 20, 30]))
            .save(&source)
            .unwrap();
        fs::write(
            &path,
            json!({"vault_root":root,"recent_vaults":[root]}).to_string(),
        )
        .unwrap();
        let (tx, rx) = mpsc::channel();
        let (out, events) = mpsc::channel();
        let thread = std::thread::spawn(move || run(path, rx, &out));
        let receive = || {
            let mut data = None;
            loop {
                match events
                    .recv_timeout(std::time::Duration::from_secs(30))
                    .unwrap()
                {
                    Event::Error(e) => panic!("{e}"),
                    Event::Data(lib) => data = Some(lib),
                    Event::Idle => return data.unwrap(),
                    _ => {}
                }
            }
        };
        assert!(receive().assets.is_empty());
        tx.send(Command::Folder(String::new())).unwrap();
        let dir = receive().folders[0].relative_path.clone();
        tx.send(Command::Import(
            dir.clone(),
            vec![src.to_string_lossy().into_owned()],
            ImportMode::Copy,
        ))
        .unwrap();
        let lib = receive();
        assert_eq!(lib.assets.len(), 1);
        let a = &lib.assets[0];
        assert_eq!(a.width, Some(5));
        assert!(!a.palette.is_empty());
        assert!(crate::Filter::Folder(dir).accepts(a));
        tx.send(Command::Pin(a.id.clone(), true)).unwrap();
        assert!(receive().assets[0].pinned);
        tx.send(Command::Meta(
            a.id.clone(),
            Some(vec!["中文".into()]),
            Some("Prompt".into()),
            Some(4),
        ))
        .unwrap();
        let edited = receive();
        assert_eq!(edited.assets[0].rating, 4);
        assert_eq!(edited.assets[0].note, "Prompt");
        tx.send(Command::Relocate(
            a.id.clone(),
            Some("新名字.png".into()),
            Some(String::new()),
        ))
        .unwrap();
        let moved = receive();
        assert_eq!(moved.assets[0].id, a.id);
        assert_eq!(moved.assets[0].tags, ["中文"]);
        assert!(root.join("新名字.png").is_file());
        assert!(!Path::new(&a.abs_path).exists());
        tx.send(Command::Delete(
            HashSet::from([a.id.clone()]),
            LocalDeleteMode::Permanent,
        ))
        .unwrap();
        assert!(receive().assets.is_empty());
        assert!(source.exists());
        tx.send(Command::Cloud(true)).unwrap();
        receive();
        tx.send(Command::Switch(src.clone())).unwrap();
        assert_eq!(receive().root, src);
        assert_eq!(
            read(&tmp.path().join("app_config.json")).unwrap()["cloudFirstIngest"],
            true
        );
        drop(tx);
        thread.join().unwrap().unwrap();
    }

    #[test]
    fn reject_unsafe_paths() {
        for p in [
            "../outside",
            "/absolute",
            ".folio/folio.db",
            "dir/../../other",
        ] {
            assert!(validate_relative(p).is_err());
        }
    }

    #[test]
    fn filtering() {
        use crate::Filter;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("a/b")).unwrap();
        fs::create_dir(root.join(".folio")).unwrap();
        for f in ["x.txt", "a/b/y.txt"] {
            fs::write(root.join(f), "ok").unwrap();
        }
        let db = VaultDb::open(&root.join(".folio/folio.db")).unwrap();
        scanner::scan_vault(root, &db).unwrap();
        let items = db.list_assets().unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(checked_paths(root, &items).unwrap().len(), 2);
        for a in items {
            assert_eq!(Filter::Loose.accepts(&a), a.name == "x.txt");
            assert_eq!(Filter::Folder("a".into()).accepts(&a), a.name == "y.txt");
            assert!(Filter::Kind("doc".into()).accepts(&a));
        }
    }
}

fn config_path() -> Result<PathBuf, String> {
    Ok(dirs::config_dir()
        .ok_or("配置目录不可用")?
        .join("com.daily233.folio/app_config.json"))
}
pub fn config() -> Result<Value, String> {
    let path = config_path()?;
    let data = fs::read(path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&data).map_err(|e| e.to_string())
}
