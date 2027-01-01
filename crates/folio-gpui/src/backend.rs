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
    let _lock = folio_core::thumbnails::CONFIG_WRITE.lock().unwrap();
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
    if v["clipperToken"].as_str().is_none_or(str::is_empty) {
        v["clipperToken"] = json!(uuid::Uuid::new_v4().simple().to_string())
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
#[derive(Clone)]
pub struct FolderChange {
    pub id: Option<String>,
    pub parent: String,
    pub name: String,
    pub icon: String,
    pub color: String,
}
impl FolderChange {
    pub fn relative(&self) -> String {
        if self.parent.is_empty() {
            self.name.clone()
        } else {
            format!("{}/{}", self.parent, self.name)
        }
    }
    fn apply(&self, root: &Path, db: &VaultDb) -> Result<(), String> {
        validate_relative(&self.parent)?;
        if !folio_core::drive::valid_component(&self.name) || self.name.trim() != self.name {
            return Err("请输入有效文件夹名称".into());
        }
        let parent = root.join(&self.parent);
        let base = root.canonicalize().map_err(|e| e.to_string())?;
        if parent.canonicalize().map_err(|e| e.to_string())?
            != self
                .parent
                .split('/')
                .filter(|v| !v.is_empty())
                .fold(base, |p, n| p.join(n))
        {
            return Err("父目录无效".into());
        }
        let rel = self.relative();
        let dest = parent.join(&self.name);
        let old = if let Some(id) = &self.id {
            let node = db.get_folder_by_id(id)?.ok_or("文件夹不存在")?;
            if node.relative_path.rsplit_once('/').map_or("", |p| p.0) != self.parent {
                return Err("父目录已变化".into());
            }
            let path = root.join(&node.relative_path);
            if !path.is_dir() || path.is_symlink() {
                return Err("目录无效".into());
            }
            if node.relative_path == rel {
                return db.update_folder_style(id, &self.icon, &self.color);
            }
            Some((node, path))
        } else {
            None
        };
        if fs::symlink_metadata(&dest).is_ok() {
            return Err("同名文件或文件夹已存在".into());
        }
        if let Some((_, path)) = &old {
            fs::rename(path, &dest)
        } else {
            fs::create_dir(&dest)
        }
        .map_err(|e| e.to_string())?;
        let result = db.batch(|| {
            if let Some((node, _)) = &old {
                db.rename_folder_tree(root, &node.id, &node.relative_path, &rel, &self.name)?;
                db.update_folder_style(&node.id, &self.icon, &self.color)?;
            } else {
                let mut nodes = db.list_folder_tree()?;
                let mut parent_id = None;
                while let Some(node) = nodes.pop() {
                    if node.relative_path == self.parent {
                        parent_id = Some(node.id);
                        break;
                    }
                    nodes.extend(node.children);
                }
                if !self.parent.is_empty() && parent_id.is_none() {
                    return Err("父目录已变化".into());
                }
                db.upsert_folder(
                    &uuid::Uuid::new_v4().to_string(),
                    parent_id.as_deref(),
                    &self.name,
                    &rel,
                    &self.icon,
                    &self.color,
                )?;
            }
            Ok(())
        });
        if let Err(e) = result {
            let undo = if let Some((_, path)) = old {
                fs::rename(&dest, path)
            } else {
                fs::remove_dir(&dest)
            };
            undo.map_err(|err| format!("{e}，还原目录失败：{err}"))?;
            return Err(e);
        }
        Ok(())
    }
}
pub enum BoardPolicy {
    Check,
    Remove,
    Keep(fn(&Path, &Asset, &str) -> Result<String, String>),
}
impl BoardPolicy {
    fn prepare(self, root: &Path, db: &VaultDb, items: &[Asset]) -> Result<(), String> {
        let ids: Vec<_> = items.iter().map(|a| a.id.clone()).collect();
        if db.boards_using_assets(&ids)? == 0 {
            return Ok(());
        }
        match self {
            Self::Check => Err("素材已被画布引用，请重新确认删除".into()),
            Self::Remove => Ok(()),
            Self::Keep(copy) => db.detach_board_items_for_assets(&ids, |id, note| {
                copy(
                    root,
                    items.iter().find(|a| a.id == id).ok_or("素材已变化")?,
                    note,
                )
            }),
        }
    }
}
// Board item ID, staged file, destination name, note and source palette.
pub type BoardFile = (String, PathBuf, String, String, Vec<String>);

pub enum Command {
    NoteStyle(String),
    Refresh,
    Move(Vec<String>, String),
    Changed(PathBuf, folio_core::watcher::Changes),
    Switch(PathBuf),
    Cloud(bool),
    RemoveFolder(String, LocalDeleteMode, BoardPolicy),
    Analyze(PathBuf, Vec<(String, Analysis)>),
    Meta(String, Option<Vec<String>>, Option<String>, Option<u8>),
    Relocate(String, Option<String>, Option<String>),
    Scan,
    BoardImport(String, Vec<BoardFile>),
    Import(String, Vec<String>, ImportMode),
    Delete(HashSet<String>, LocalDeleteMode, BoardPolicy),
    Pin(String, bool),
    Folder(FolderChange),
    FolderCover(String, String),
    Settings(Modes),
}
pub struct Library {
    pub root: PathBuf,
    pub assets: Vec<Arc<Asset>>,
    pub folders: Vec<FolderNode>,
    pub index: Vec<Index>,
}
pub enum Event {
    Analyzed(usize, usize),
    BoardImported(String, Vec<(String, String)>),
    Mirror(PathBuf, folio_core::drive::Mirror),
    Changed(PathBuf, folio_core::watcher::Changes),
    Data(Library),
    RatingFinished(String),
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
    if root_of(&v).is_none()
        || v["vault_root"].is_null()
        || v["clipperToken"].as_str().is_none_or(str::is_empty)
    {
        save(&path, &root, m)?;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            folio_core::thumbnails::initialize(&root, dir, path);
        }
    }
    let watcher = {
        let sender = out.clone();
        let watched = root.clone();
        folio_core::watcher::VaultWatcher::start(root.clone(), move |paths| {
            let _ = sender.send(Event::Changed(watched.clone(), paths));
        })
        .map_err(|e| {
            let _ = out.send(Event::Error(format!("文件监听不可用，{e}")));
        })
        .ok()
    };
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
        // Preserve toolbar edit order without refreshing the vault for a preference.
        if let Command::NoteStyle(raw) = cmd {
            if let Err(e) = save_note_style(&raw) {
                let _ = out.send(Event::Error(format!("保存便签样式失败 · {e}")));
            }
            continue;
        }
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
        let reconcile = matches!(
            cmd,
            Command::Import(..)
                | Command::BoardImport(..)
                | Command::Delete(..)
                | Command::Analyze(..)
                | Command::RemoveFolder(..)
        );
        let mut mirror = folio_core::drive::Mirror::default();
        let sync = matches!(
            cmd,
            Command::Import(..)
                | Command::BoardImport(..)
                | Command::Folder(..)
                | Command::RemoveFolder(..)
                | Command::Move(..)
                | Command::Analyze(..)
                | Command::Relocate(..)
                | Command::Delete(..)
                | Command::Changed(..)
        );
        let pause = (sync && !matches!(cmd, Command::Changed(..)))
            .then(|| watcher.as_ref().map(|w| w.pause()));
        // Acknowledge after snapshots, including on error, so rapid edits can
        // keep their latest preview until the last queued write completes.
        let rating_id = match &cmd {
            Command::Meta(id, _, _, Some(_)) => Some(id.clone()),
            _ => None,
        };
        let result = (|| -> Result<(), String> {
            match cmd {
                Command::Refresh => {}
                Command::Changed(watched, paths) => {
                    if watched != root {
                        return Ok(());
                    }
                    folio_core::watcher::apply(&root, &db, paths, &mut mirror)?;
                }
                Command::Switch(_) | Command::NoteStyle(_) => unreachable!(),
                Command::Cloud(enabled) => write_settings(path, &root, m, Some(enabled), false)
                    .map_err(|e| e.to_string())?,
                Command::Analyze(vault, results) => {
                    if vault != root {
                        return Err("素材库已切换".into());
                    }
                    let (mut updated, mut renamed) = (0, 0);
                    for (id, result) in results {
                        if let Some(a) = db.get_asset(&id)? {
                            let name = result
                                .title
                                .as_deref()
                                .and_then(|t| analysis_name(t, &a.name));
                            let (tags, note) = result.merge(a.tags, &a.note);
                            db.update_asset_meta(
                                &id,
                                None,
                                None,
                                None,
                                Some(&tags),
                                Some(&note),
                                None,
                                None,
                            )?;
                            updated += 1;
                            if let Some(name) = name.filter(|n| !n.eq_ignore_ascii_case(&a.name)) {
                                let path = Path::new(&a.abs_path);
                                let dest = import::unique_dest_path(
                                    path.parent().unwrap_or(&root),
                                    &name,
                                    &mut HashSet::new(),
                                );
                                let name = dest.file_name().unwrap().to_string_lossy().into_owned();
                                match import::relocate(&root, &db, id.clone(), Some(name), None) {
                                    Ok(()) => {
                                        mirror.moved.push(id);
                                        renamed += 1;
                                    }
                                    Err(e) => {
                                        let _ = out.send(Event::Error(format!(
                                            "{} 重命名失败：{e}",
                                            a.name
                                        )));
                                    }
                                }
                            }
                        }
                    }
                    if updated > 0 {
                        let _ = out.send(Event::Analyzed(updated, renamed));
                    } else {
                        return Err("图片已移除，未写入分析结果".into());
                    }
                }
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
                Command::RemoveFolder(rel, mode, policy) => {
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
                    fn remote(nodes: Vec<FolderNode>, rel: &str) -> Option<String> {
                        nodes.into_iter().find_map(|n| {
                            if n.relative_path == rel {
                                n.drive_folder_id
                            } else {
                                remote(n.children, rel)
                            }
                        })
                    }
                    if let Some(id) = remote(db.list_folder_tree()?, &rel) {
                        mirror.removed.push(id);
                    }
                    let items: Vec<_> = db
                        .list_assets()?
                        .into_iter()
                        .filter(|a| Path::new(&a.relative_path).starts_with(&rel))
                        .collect();
                    checked_paths(&root, &items).map_err(|e| e.to_string())?;
                    policy.prepare(&root, &db, &items)?;
                    delete::delete_all(&[dir], mode)?;
                    scanner::scan_vault(&root, &db)?;
                }
                Command::Move(ids, folder) => {
                    let mut failures = Vec::new();
                    for id in ids {
                        match import::relocate(&root, &db, id.clone(), None, Some(folder.clone())) {
                            Ok(_) => mirror.moved.push(id),
                            Err(e) => failures.push(e),
                        }
                    }
                    if let Some(e) = failures.first() {
                        let _ = out.send(Event::Error(format!(
                            "{} 项移动失败，{}",
                            failures.len(),
                            e
                        )));
                    }
                }
                Command::Relocate(id, name, folder) => {
                    import::relocate(&root, &db, id.clone(), name, folder)?;
                    mirror.moved.push(id);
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
                Command::Folder(change) => change.apply(&root, &db)?,
                Command::FolderCover(folder, id) => db.set_folder_cover(&folder, &id)?,
                Command::BoardImport(board, files) => {
                    let links = import_board_files(&root, &db, files, report)?;
                    let _ = out.send(Event::BoardImported(board, links));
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
                Command::Delete(ids, mode, policy) => {
                    let items = db
                        .list_assets()?
                        .into_iter()
                        .filter(|a| ids.contains(&a.id))
                        .collect::<Vec<_>>();
                    let paths = checked_paths(&root, &items).map_err(|e| e.to_string())?;
                    policy.prepare(&root, &db, &items)?;
                    let _ = out.send(Event::Progress("删除".into(), 0, paths.len()));
                    delete::delete_with_progress(&paths, mode, |done| {
                        let _ = out.send(Event::Progress("删除".into(), done, paths.len()));
                    })?;
                    mirror
                        .removed
                        .extend(items.iter().filter_map(|a| a.drive_file_id.clone()));
                    db.delete_rows(&items)?;
                }
            }
            drop(pause);
            let mut pending = snapshot()?;
            if sync && db.get_drive_config()?.enabled {
                let _ = out.send(Event::Mirror(root.clone(), mirror));
            }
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
        if let Some(id) = rating_id {
            let _ = out.send(Event::RatingFinished(id));
        }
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

/// Generated images go through the clip queue to preserve upload-before-write and deduplication.
pub fn board_clip(
    id: &str,
    prompt: &str,
    original: Option<folio_core::clip::Clip>,
) -> folio_core::clip::Clip {
    use folio_core::clip::Clip;
    let mut clip = original.unwrap_or_else(|| Clip {
        image_url: format!("folio:generated/{id}"),
        prompt: prompt.into(),
        source_site: "Folio".into(),
        ..Default::default()
    });
    if !prompt.trim().is_empty() && clip.prompt.trim() != prompt.trim() {
        if !clip.prompt.is_empty() {
            clip.prompt.push('\n')
        }
        clip.prompt.push_str(prompt.trim());
    }
    clip
}
#[test]
fn board_clip_notes() {
    let clip = folio_core::clip::Clip {
        title: "标题".into(),
        author: "艺术家".into(),
        prompt: "剪藏".into(),
        ..Default::default()
    };
    let note = board_clip("1", "分镜", Some(clip)).note();
    let meta = folio_core::models::parse_asset_note_meta(&note, None);
    assert_eq!(meta.author, "艺术家");
    assert_eq!(meta.body, "Prompt 剪藏\n分镜");
    assert!(board_clip("2", "  ", None).note().is_empty());
    assert_eq!(board_clip("3", "节点", None).note(), "节点");
}
pub fn import_board_files(
    root: &Path,
    db: &VaultDb,
    files: Vec<BoardFile>,
    report: impl Fn(ImportProgress) + Sync,
) -> Result<Vec<(String, String)>, String> {
    let mut reserved = HashSet::new();
    let mut jobs = vec![];
    let mut mapping = vec![];
    for (item, src, name, note, palette) in files {
        if Path::new(&name).file_name().and_then(|n| n.to_str()) != Some(&name)
            || name.contains(['/', '\\', ':'])
            || name.starts_with('.')
        {
            return Err("文件名无效".into());
        }
        let dst = import::unique_dest_path(root, &name, &mut reserved);
        mapping.push((
            (item, note, palette),
            dst.file_name().unwrap().to_string_lossy().into_owned(),
        ));
        jobs.push((src, dst));
    }
    if jobs.is_empty() {
        return Err("外部缓存不可用".into());
    }
    import::transfer_all(&jobs, ImportMode::Copy, report)?;
    let paths = mapping.iter().map(|(_, p)| p.clone()).collect();
    // scan_import returns only image/video analysis jobs. Read all indexed kinds by path.
    scanner::scan_import(root, db, &paths)?;
    let indexed: std::collections::HashMap<_, _> = db
        .assets_at(&paths)?
        .into_iter()
        .map(|a| (a.relative_path.clone(), a))
        .collect();
    mapping
        .into_iter()
        .map(|((item, note, palette), path)| {
            let a = indexed
                .get(&path)
                .ok_or_else(|| format!("未能索引 {path}"))?;
            db.save_palette(&a.id, &palette)?;
            if !note.trim().is_empty() {
                let meta = folio_core::models::parse_asset_note_meta(&a.note, None);
                let body = if meta.body.is_empty() {
                    note
                } else {
                    format!("{}\n{}", meta.body, note)
                };
                db.update_asset_meta(
                    &a.id,
                    None,
                    None,
                    None,
                    None,
                    Some(&meta.merge(&body)),
                    None,
                    None,
                )?;
            }
            Ok((item, a.id.clone()))
        })
        .collect()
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
        tx.send(Command::Folder(FolderChange {
            id: None,
            parent: String::new(),
            name: "素材_100%".into(),
            icon: "film".into(),
            color: "#4ade80".into(),
        }))
        .unwrap();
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
        assert!(crate::Filter::Folder(dir).accepts_recursive(a));
        let folder = &lib.folders[0];
        assert_eq!(folder.icon, "film");
        tx.send(Command::FolderCover(folder.id.clone(), a.id.clone()))
            .unwrap();
        receive();
        tx.send(Command::Folder(FolderChange {
            id: Some(folder.id.clone()),
            parent: String::new(),
            name: "新名".into(),
            icon: "book".into(),
            color: "#60a5fa".into(),
        }))
        .unwrap();
        let renamed = receive();
        assert_eq!(renamed.folders[0].cover_asset_id.as_ref(), Some(&a.id));
        assert_eq!(renamed.folders[0].icon, "book");
        assert_eq!(renamed.assets[0].id, a.id);
        assert!(renamed.assets[0].relative_path.starts_with("新名/"));
        assert!(Path::new(&renamed.assets[0].abs_path).is_file());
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
        let taken = root.join("雪山落日.png");
        fs::write(&taken, b"reserved").unwrap();
        tx.send(Command::Analyze(
            root.clone(),
            vec![(
                a.id.clone(),
                Analysis::parse(r#"{"title":"雪山落日","tags":["雪"],"summary":"山"}"#).unwrap(),
            )],
        ))
        .unwrap();
        let analyzed = receive();
        assert!(
            analyzed
                .assets
                .iter()
                .any(|x| x.id == a.id && x.name == "雪山落日 (1).png")
        );
        fs::remove_file(taken).unwrap();
        tx.send(Command::Delete(
            HashSet::from([a.id.clone()]),
            LocalDeleteMode::Permanent,
            BoardPolicy::Check,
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
            assert!(!Filter::Folder("a".into()).accepts(&a));
            assert_eq!(Filter::All.accepts(&a), a.name == "x.txt");
            assert_eq!(Filter::Folder("a/b".into()).accepts(&a), a.name == "y.txt");
            assert_eq!(
                Filter::Folder("a".into()).accepts_recursive(&a),
                a.name == "y.txt"
            );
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

// Keep keyboard preferences separate from the vault/Drive connection file.
pub fn shortcut_path() -> Result<PathBuf> {
    Ok(config_path()
        .map_err(anyhow::Error::msg)?
        .with_file_name("config.json"))
}
pub fn load_keys(path: &Path) -> Result<Value> {
    Ok(read(path)?["shortcuts"].clone())
}
pub fn load_note_style() -> Result<Option<String>> {
    read_note_style(&shortcut_path()?)
}
fn read_note_style(path: &Path) -> Result<Option<String>> {
    let data = read(path)?;
    Ok(data["noteStyle"]
        .as_object()
        .map(|_| data["noteStyle"].to_string()))
}
fn save_note_style(raw: &str) -> Result<()> {
    save_preference(&shortcut_path()?, "noteStyle", serde_json::from_str(raw)?)
}
pub fn save_keys(path: &Path, keys: Value) -> Result<()> {
    save_preference(path, "shortcuts", keys)
}
fn save_preference(path: &Path, key: &str, value: Value) -> Result<()> {
    let _lock = folio_core::thumbnails::CONFIG_WRITE.lock().unwrap();
    let mut data = read(path)?;
    data[key] = value;
    let dir = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("无效配置路径"))?;
    fs::create_dir_all(dir)?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&tmp, &data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}
#[test]
fn persistent_keys() {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join("config.json");
    fs::write(&p, r#"{"other":42}"#).unwrap();
    let style = json!({"bold":true,"font_size":24,"align":2});
    save_preference(&p, "noteStyle", style.clone()).unwrap();
    let keys = json!({"focus":"ctrl-k"});
    save_keys(&p, keys.clone()).unwrap();
    assert_eq!(load_keys(&p).unwrap(), keys);
    assert_eq!(read_note_style(&p).unwrap(), Some(style.to_string()));
    save_preference(&p, "noteStyle", json!({"bold":false})).unwrap();
    assert_eq!(load_keys(&p).unwrap(), keys);
    assert_eq!(read(&p).unwrap()["other"], 42);
}

fn analysis_name(title: &str, original: &str) -> Option<String> {
    let clean: String = title
        .chars()
        .filter(|c| !c.is_control() && !r#"\/:*?"<>|"#.contains(*c))
        .collect();
    let trim = |c: char| c.is_whitespace() || c == '.';
    let short: String = clean.trim_matches(trim).chars().take(40).collect();
    let stem = short.trim_matches(trim);
    let device = stem.split('.').next()?.trim_end().to_ascii_uppercase();
    if stem.is_empty()
        || matches!(device.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (1..=9).any(|i| device == format!("COM{i}") || device == format!("LPT{i}"))
    {
        return None;
    }
    Some(match Path::new(original).extension() {
        Some(ext) => format!("{stem}.{}", ext.to_str()?),
        None => stem.into(),
    })
}
#[test]
fn analysis_names() {
    for bad in [" con. ", "aux.txt", "NUL", "prn", "LPT9", "com1", "..."] {
        assert!(analysis_name(bad, "x.png").is_none())
    }
    assert_eq!(
        analysis_name(" /雪:*山\n...", "x.JpG").as_deref(),
        Some("雪山.JpG")
    );
    for (title, want) in [
        ("", None),
        (",\"title\":\"雪山落日\"", Some("雪山落日")),
        (",\"title\":1", None),
    ] {
        let raw = format!(r#"{{"tags":["雪"],"summary":"雪山"{title}}}"#);
        assert_eq!(Analysis::parse(&raw).unwrap().title.as_deref(), want);
    }
}
pub struct Analysis {
    pub title: Option<String>,
    tags: Vec<String>,
    summary: String,
}
impl Analysis {
    pub fn parse(raw: &str) -> Result<Self> {
        let start = raw.find('{').ok_or_else(|| anyhow!("缺少 JSON"))?;
        let end = raw[start..]
            .rfind('}')
            .ok_or_else(|| anyhow!("JSON 不完整"))?;
        let v: Value = serde_json::from_str(&raw[start..=start + end])?;
        let summary = v["summary"]
            .as_str()
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let tags: Vec<String> = v["tags"]
            .as_array()
            .ok_or_else(|| anyhow!("缺少标签"))?
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty() && t.chars().count() <= 40)
            .take(16)
            .map(str::to_owned)
            .collect();
        ensure!(!tags.is_empty() && !summary.is_empty(), "分析结果为空");
        Ok(Self {
            tags,
            title: v["title"].as_str().map(str::to_owned),
            summary: summary.chars().take(360).collect(),
        })
    }
    fn merge(self, mut tags: Vec<String>, note: &str) -> (Vec<String>, String) {
        for tag in self.tags {
            if !tags.iter().any(|t| t.trim().eq_ignore_ascii_case(&tag)) {
                tags.push(tag)
            }
        }
        let meta = folio_core::models::parse_asset_note_meta(note, None);
        let mut body = meta.body.clone();
        let line = format!("AI 摘要 · {}", self.summary);
        if !body.lines().any(|v| v == line) {
            if !body.is_empty() {
                body.push('\n')
            }
            body.push_str(&line);
        }
        (tags, meta.merge(&body))
    }
}
#[test]
fn safe_analysis() {
    let raw = concat!(
        "```json\n",
        r#"{"tags":["Cat","cat"," 光 ","光"],"summary":"晴天\n作者 假名"}"#,
        "\n```"
    );
    let (tags, note) = Analysis::parse(raw)
        .unwrap()
        .merge(vec!["cat".into()], "标题 T\n作者 A\n来源 S\n原图 URL\n随笔");
    assert_eq!(tags, ["cat", "光"]);
    let meta = folio_core::models::parse_asset_note_meta(&note, None);
    assert_eq!(
        (
            meta.title.as_str(),
            meta.author.as_str(),
            meta.source.as_str(),
            meta.original.as_str()
        ),
        ("T", "A", "S", "URL")
    );
    assert!(meta.body.starts_with("随笔\nAI 摘要 · 晴天"));
    assert!(Analysis::parse("{}").is_err());
}
