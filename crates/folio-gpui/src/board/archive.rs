mod sniff;
use super::{archive_rules::*, *};
use anyhow::{Context as _, Result, ensure};
use folio_core::models::NodeEndpoint::*;
use ring::digest;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};

pub(crate) const IMPORT: &str = "导入画布文件 (.fol)…";
pub(crate) const EXPORT: &str = "导出画布文件 (.fol)…";
const JSON_LIMIT: u64 = 32 << 20;
const FILE_LIMIT: u64 = 16 << 30;
const TOTAL_LIMIT: u64 = 64 << 30;
const MAX_FILES: usize = 10003;

pub(crate) fn is_fol(p: &Path) -> bool {
    p.extension().is_some_and(|s| s.eq_ignore_ascii_case("fol"))
}
#[derive(Serialize, Deserialize)]
struct Manifest {
    format: String,
    schema_version: u32,
    app_version: String,
    exported_at: u64,
    board_name: String,
    item_count: usize,
    media_count: usize,
    missing_count: usize,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Entry {
    key: String,
    archive_path: String,
    sha256: String,
    pub(super) name: String,
    kind: String,
    pub(super) format: String,
    pub(super) bytes: u64,
    pub(super) width: Option<u32>,
    pub(super) height: Option<u32>,
    pub(super) duration: Option<f64>,
    pub(super) fps: Option<String>,
    pub(super) codec: Option<String>,
    pub(super) prompt: Option<String>,
    pub(super) note: String,
    pub(super) palette: Vec<String>,
    pub(super) source_url: Option<String>,
    item_ids: Vec<String>,
}
fn public_source(raw: &str) -> bool {
    let Ok(url) = reqwest::Url::parse(raw) else {
        return false;
    };
    matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none()
        && !url.query_pairs().any(|(name, _)| {
            let key = name.to_ascii_lowercase();
            matches!(
                key.as_str(),
                "key" | "apikey" | "api_key" | "api-key" | "auth" | "signature"
            ) || key.contains("token")
                || key.ends_with("-signature")
        })
}
fn cache_extension(name: &str, kind: &str) -> String {
    name.rsplit_once('.')
        .map(|(_, ext)| ext)
        .filter(|ext| backend::board_names::safe_extension(ext, kind))
        .unwrap_or("blob")
        .to_ascii_lowercase()
}
fn transfer(mut input: impl Read, mut out: impl Write, size: u64) -> Result<String> {
    ensure!(size <= FILE_LIMIT, "原件过大");
    let mut ctx = digest::Context::new(&digest::SHA256);
    let mut buf = vec![0; 256 * 1024];
    let mut count = 0;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        ensure!(count <= size, "原件大小异常");
        ctx.update(&buf[..n]);
        out.write_all(&buf[..n])?;
    }
    ensure!(count == size, "原件不完整");
    Ok(ctx
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}
fn put(z: &mut ZipWriter<&mut File>, name: &str, value: &impl Serialize) -> Result<u64> {
    let bytes = serde_json::to_vec(value)?;
    ensure!(bytes.len() as u64 <= JSON_LIMIT, "画布数据过大");
    z.start_file(
        name,
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
    )?;
    z.write_all(&bytes)?;
    Ok(bytes.len() as u64)
}
fn export(
    selected: &Path,
    mut b: Board,
    resolve: impl Fn(&BoardItem) -> Option<Arc<Asset>>,
) -> Result<usize> {
    let path = destination(selected);
    let replace = path.try_exists().context("无法检查保存路径")?;
    ensure!(
        !replace || path == selected,
        "同名画布文件已存在，请选择其他文件名"
    );
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().context("无效路径")?)
        .context("无法在目标目录创建临时文件")?;
    let mut z = ZipWriter::new(tmp.as_file_mut());
    let mut assets: Vec<Entry> = vec![];
    let mut paths = HashMap::<String, usize>::new();
    let mut packed = HashSet::new();
    let mut missing = 0;
    let mut total = 0;
    // Exclude annotation records left behind by a removed placement.
    let images: HashSet<_> = b
        .items
        .iter()
        .filter(|i| i.kind == "image")
        .map(|i| i.id.as_str())
        .collect();
    b.annotations.retain(|id, _| images.contains(id.as_str()));
    let recipes: HashMap<_, _> = b
        .recipes
        .iter()
        .filter(|n| !n.prompt.is_empty())
        .map(|n| (&n.id, &n.prompt))
        .collect();
    for i in &mut b.items {
        if i.asset_id.is_none() && !external::external(i) {
            continue;
        }
        let asset = resolve(i);
        let prompt = external::stored_prompt(i).or_else(|| recipes.get(&i.id).copied().cloned());
        i.note_text.clear();
        i.asset_id = None;
        let Some(a) = asset else {
            missing += 1;
            continue;
        };
        let mut f = match File::open(&a.abs_path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                missing += 1;
                continue;
            }
            Err(e) => return Err(e).with_context(|| format!("打不开原件「{}」", a.name)),
        };
        let name = if a.name.is_empty() {
            Path::new(&a.abs_path)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("未命名素材")
        } else {
            &a.name
        };
        let detected = sniff::detect(&mut f)?;
        if !a.file_type.is_empty() {
            i.kind.clone_from(&a.file_type)
        } else if i.kind.is_empty() {
            i.kind = detected.map_or("doc", |m| m.0).into()
        }
        let format = match detected {
            Some((_, format, _)) => format,
            None if a.format.is_empty() => "FILE",
            None => &a.format,
        };
        let source_url = a.source_url.clone().filter(|s| public_source(s));
        let bytes = f.metadata()?.len();
        if let Some(&index) = paths.get(&a.abs_path) {
            let previous = &mut assets[index];
            if previous.prompt == prompt
                && previous.name == name
                && previous.kind == i.kind
                && previous.format == format
                && previous.bytes == bytes
                && previous.width == a.width
                && previous.height == a.height
                && previous.duration == a.duration_sec
                && previous.fps == a.fps
                && previous.codec == a.codec
                && previous.note == a.note
                && previous.palette == a.palette
                && previous.source_url == source_url
            {
                previous.item_ids.push(i.id.clone());
                continue;
            }
        }
        let key =
            transfer(&mut f, io::sink(), bytes).with_context(|| format!("读取「{name}」失败"))?;
        let archive_path = format!("blobs/{key}");
        if packed.insert(key.clone()) {
            total += bytes;
            ensure!(
                total <= TOTAL_LIMIT && packed.len() + 3 <= MAX_FILES,
                "画布工程过大"
            );
            z.start_file(
                &archive_path,
                SimpleFileOptions::default()
                    .compression_method(CompressionMethod::Stored)
                    .large_file(bytes >= u32::MAX as u64),
            )?;
            f.rewind()?;
            ensure!(
                transfer(f, &mut z, bytes).with_context(|| format!("写入「{name}」失败"))? == key,
                "原件「{name}」已更改"
            );
        }
        paths.insert(a.abs_path.clone(), assets.len());
        assets.push(Entry {
            sha256: key.clone(),
            key,
            archive_path,
            name: name.to_owned(),
            kind: i.kind.clone(),
            format: format.into(),
            bytes,
            width: a.width,
            height: a.height,
            duration: a.duration_sec,
            fps: a.fps.clone(),
            codec: a.codec.clone(),
            prompt,
            note: a.note.clone(),
            palette: a.palette.clone(),
            source_url,
            item_ids: vec![i.id.clone()],
        });
    }
    let manifest = Manifest {
        format: "folio-board".into(),
        schema_version: 2,
        app_version: env!("CARGO_PKG_VERSION").into(),
        exported_at: std::time::UNIX_EPOCH.elapsed()?.as_secs(),
        board_name: b.name.clone(),
        item_count: b.items.len(),
        media_count: packed.len(),
        missing_count: missing,
    };
    total += put(&mut z, "manifest.json", &manifest)?;
    total += put(&mut z, "board.json", &b)?;
    total += put(&mut z, "assets.json", &assets)?;
    ensure!(total <= TOTAL_LIMIT, "画布工程过大");
    let file = z.finish().context("工程打包未完成")?;
    file.sync_all().context("无法写入磁盘")?;
    let size = file.metadata()?.len();
    // Close the writer before renaming, including on Windows and synced folders.
    let tmp = tmp.into_temp_path();
    if replace {
        tmp.persist(&path)
    } else {
        tmp.persist_noclobber(&path)
    }
    .map_err(|e| e.error)
    .context("无法保存工程，请检查目录权限或文件占用")?;
    let saved = fs::metadata(path).context("保存后找不到工程文件")?;
    ensure!(
        saved.is_file() && saved.len() == size,
        "保存后的工程大小异常"
    );
    Ok(missing)
}

fn read_json<T: serde::de::DeserializeOwned>(z: &mut ZipArchive<File>, name: &str) -> Result<T> {
    let mut data = vec![];
    let file = z.by_name(name)?;
    let size = file.size();
    ensure!(size <= JSON_LIMIT, "画布数据过大");
    file.take(size + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 == size, "画布数据长度不符");
    Ok(serde_json::from_slice(&data)?)
}
// Keep cache paths under RAII ownership until SQLite has accepted the board.
struct Pending {
    board: Board,
    files: Vec<tempfile::TempPath>,
    missing: usize,
}
fn load(path: &Path, dir: &Path, local: &[Arc<Asset>]) -> Result<Pending> {
    let input = File::open(path)?;
    ensure!(
        input.metadata()?.len() <= TOTAL_LIMIT + (128 << 20),
        "工程文件过大"
    );
    let mut z = ZipArchive::new(input)?;
    ensure!((3..=MAX_FILES).contains(&z.len()), "工程文件数量异常");
    let mut total = 0u64;
    let mut media = HashSet::new();
    for idx in 0..z.len() {
        let f = z.by_index(idx)?;
        let name = f.name();
        ensure!(
            f.is_file() && !f.is_symlink() && f.name_raw() == name.as_bytes(),
            "非法路径"
        );
        if matches!(name, "manifest.json" | "board.json" | "assets.json") {
            ensure!(f.size() <= JSON_LIMIT, "画布数据过大");
            ensure!(
                f.compression() == CompressionMethod::Stored && f.size() == f.compressed_size(),
                "画布数据格式错误"
            );
        } else {
            ensure!(
                blob_path(name)
                    && media.insert(name.to_owned())
                    && f.compression() == CompressionMethod::Stored
                    && f.size() == f.compressed_size()
                    && f.size() <= FILE_LIMIT,
                "非法媒体条目"
            )
        }
        total += f.size();
        ensure!(total <= TOTAL_LIMIT, "工程过大");
    }
    let m: Manifest = read_json(&mut z, "manifest.json")?;
    ensure!(
        m.format == "folio-board" && m.schema_version == 2,
        "不支持的画布工程版本"
    );
    let mut b: Board = read_json(&mut z, "board.json")?;
    let assets: Vec<Entry> = read_json(&mut z, "assets.json")?;
    ensure!(
        m.board_name == b.name
            && !b.name.trim().is_empty()
            && m.item_count == b.items.len()
            && m.media_count == media.len(),
        "工程清单不符"
    );
    let mut refs = HashMap::new();
    let mut ids = HashMap::new();
    for i in &mut b.items {
        ensure!(
            !i.id.is_empty()
                && ids
                    .insert(i.id.clone(), Uuid::new_v4().to_string())
                    .is_none(),
            "重复画布项"
        );
        i.asset_id = None;
        if external::external(i) {
            i.note_text.clear();
            refs.insert(i.id.clone(), i);
        }
    }
    let sizes: HashSet<_> = assets.iter().map(|a| a.bytes).collect();
    let mut candidates = HashMap::<_, Vec<_>>::new();
    for a in local.iter().filter(|a| sizes.contains(&a.size_bytes)) {
        candidates.entry(a.size_bytes).or_default().push(a);
    }
    let mut hits = HashMap::new();
    // One ZIP member can have several display names or even extensions.
    let mut cache = HashMap::new();
    let mut files = vec![];
    let mut expanded = 0usize;
    for mut a in assets {
        a.source_url = a.source_url.filter(|s| public_source(s));
        ensure!(
            a.sha256 == a.key
                && blob_path(&a.archive_path)
                && a.archive_path == format!("blobs/{}", a.key)
                && !a.item_ids.is_empty(),
            "媒体清单错误"
        );
        let cache_key = a.archive_path.clone();
        if !cache.contains_key(&cache_key) {
            ensure!(media.remove(&cache_key), "缺少原件");
            let f = z.by_name(&a.archive_path)?;
            ensure!(f.size() == a.bytes, "媒体大小错误");
            if let Some(list) = candidates.get_mut(&a.bytes) {
                while !hits.contains_key(&a.key)
                    && let Some(candidate) = list.pop()
                {
                    if let Ok(file) = File::open(&candidate.abs_path)
                        && let Ok(hash) = transfer(file, io::sink(), a.bytes)
                    {
                        hits.insert(hash, candidate.id.clone());
                    }
                }
            }
            let local_id = hits.get(&a.key).cloned();
            let file = if local_id.is_some() {
                ensure!(transfer(f, io::sink(), a.bytes)? == a.key, "媒体校验失败");
                String::new()
            } else {
                fs::create_dir_all(dir)?;
                let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
                ensure!(transfer(f, &mut tmp, a.bytes)? == a.key, "媒体校验失败");
                let ext = sniff::detect(tmp.as_file_mut())?
                    .map(|m| m.2.to_owned())
                    .unwrap_or_else(|| cache_extension(&a.name, &a.kind));
                let name = format!("{}.{ext}", Uuid::new_v4());
                tmp.into_temp_path().persist_noclobber(dir.join(&name))?;
                files.push(tempfile::TempPath::try_from_path(dir.join(&name))?);
                name
            };
            cache.insert(cache_key.clone(), (local_id, file));
        }
        let (id, file) = cache.get(&cache_key).context("缺少原件")?;
        ensure!(
            z.by_name(&a.archive_path)?.size() == a.bytes,
            "原件信息不符"
        );
        let note = external::portable_source(&a, file.clone())?;
        expanded = expanded.saturating_add(note.len().saturating_mul(a.item_ids.len()));
        ensure!(expanded <= 128 << 20, "素材元数据超限");
        for item in a.item_ids {
            let i = refs.remove(&item).context("无效素材引用")?;
            ensure!(i.kind == a.kind, "画布项类型不符");
            i.asset_id = id.clone();
            if id.is_none() {
                i.note_text = note.clone();
            }
        }
    }
    ensure!(
        media.is_empty() && refs.len() == m.missing_count,
        "缺失计数错误"
    );
    drop(refs);
    // board_items.id is a database-wide primary key. Recipes share their output item's ID.
    let remap = |id: &mut String| {
        if let Some(new) = ids.get(id) {
            id.clone_from(new)
        }
    };
    let mut annotations = HashMap::new();
    for (mut id, mut rows) in b.annotations {
        ensure!(
            ids.contains_key(&id)
                && rows.iter().all(|r| {
                    let [x, y, u, v] = r.bounds;
                    0. <= x && x < u && u <= 1. && 0. <= y && y < v && v <= 1.
                }),
            "标注坐标或引用无效"
        );
        remap(&mut id);
        for (n, row) in rows.iter_mut().enumerate() {
            row.id = n as i64 + 1;
        }
        annotations.insert(id, rows);
    }
    b.annotations = annotations;
    for i in &mut b.items {
        remap(&mut i.id)
    }
    for r in &mut b.recipes {
        remap(&mut r.id)
    }
    for g in &mut b.groups {
        for id in &mut g.members {
            remap(id)
        }
    }
    for edge in &mut b.edges {
        for e in [&mut edge.from, &mut edge.to] {
            match e {
                ItemInput { item_id } | ItemOutput { item_id } => remap(item_id),
                NodeRefImageIn { node_id }
                | NodeTextOut { node_id }
                | NodePromptIn { node_id }
                | NodeImageOut { node_id } => remap(node_id),
            }
        }
    }
    Ok(Pending {
        board: b,
        files,
        missing: m.missing_count,
    })
}

fn commit(
    db: &VaultDb,
    mut pending: Pending,
    providers: &HashSet<String>,
) -> Result<(String, String)> {
    let b = &mut pending.board;
    for provider in b
        .nodes
        .iter_mut()
        .chain(&mut b.recipes)
        .map(|n| &mut n.provider_id)
        .chain(std::iter::once(&mut b.defaults.provider_id))
    {
        if provider.as_ref().is_some_and(|id| !providers.contains(id)) {
            *provider = None
        }
    }
    let list = db.list_boards()?;
    b.name = unique(&b.name, |name| list.iter().any(|v| v.name == name));
    let name = b.name.clone();
    let mut checked = HashSet::new();
    for id in b.items.iter().filter_map(|i| i.asset_id.as_ref()) {
        if checked.insert(id) {
            ensure!(
                db.get_asset(id).map_err(anyhow::Error::msg)?.is_some(),
                "素材库已变更，请重新导入"
            );
        }
    }
    let id = db.create_board(name.clone())?;
    b.id = id.clone();
    if let Err(err) = db.save_board_state(pending.board) {
        db.delete_board(id)?;
        return Err(err.into());
    }
    for mut path in pending.files {
        path.disable_cleanup(true);
    }
    Ok((id, name))
}
pub(crate) enum ExportState {
    Choosing,
    Packing,
    Saved(PathBuf, usize),
    Failed(String),
}

fn destination(selected: &Path) -> PathBuf {
    let mut path = selected.to_owned();
    if !is_fol(selected) {
        path.as_mut_os_string().push(".fol");
    }
    path
}

fn dialog() -> rfd::FileDialog {
    rfd::FileDialog::new().add_filter("Folio 画布文件", &["fol"])
}
fn notice(message: String, missing: usize) -> String {
    if missing == 0 {
        message
    } else {
        format!("{message}（{missing} 项原件缺失）")
    }
}
impl Studio {
    pub(crate) fn route_fol_drop(&mut self, paths: &[PathBuf]) -> Vec<PathBuf> {
        let (boards, files): (Vec<_>, Vec<_>) = paths.iter().cloned().partition(|p| is_fol(p));
        if !boards.is_empty() {
            self.import_fols(boards)
        }
        files
    }
    pub(crate) fn export_fol(&mut self, target: Option<String>) {
        if matches!(
            self.folio_export,
            Some(ExportState::Choosing | ExportState::Packing)
        ) {
            return;
        }
        self.flush_view();
        let mut board = if let Some(id) = target {
            let Some(db) = &self.db else { return };
            match db.get_board_detail(id) {
                Ok(b) => b,
                Err(e) => return self.error(e),
            }
        } else {
            let Some(b) = self.board.active.clone() else {
                return;
            };
            b
        };
        if let Some(db) = &self.db {
            for item in &board.items {
                if item.kind == "image"
                    && !board.annotations.contains_key(&item.id)
                    && let Some(id) = &item.asset_id
                {
                    match db.annotations(id) {
                        Ok(rows) if !rows.is_empty() => {
                            board.annotations.insert(item.id.clone(), rows);
                        }
                        Ok(_) => (),
                        Err(e) => return self.error(e),
                    }
                }
            }
        }
        let lib = Library {
            root: self.library.root.clone(),
            assets: self.library.assets.clone(),
            folders: vec![],
            index: vec![],
        };
        let done = self.done.clone();
        self.folio_export = Some(ExportState::Choosing);
        std::thread::spawn(move || {
            let Some(selected) = dialog().set_file_name(filename(&board.name)).save_file() else {
                let _ = done.send(Box::new(|s, _| {
                    s.folio_export = None;
                    s.show_message("未选择保存路径，画布未导出".into());
                }));
                return;
            };
            let _ = done.send(Box::new(|s, _| s.folio_export = Some(ExportState::Packing)));
            let result = export(&selected, board, |i| external::resolve(i, &lib))
                .map(|count| ExportState::Saved(destination(&selected), count));
            let _ = done.send(Box::new(move |s, _| {
                s.folio_export =
                    Some(result.unwrap_or_else(|e| ExportState::Failed(format!("{e:#}"))));
            }));
        });
    }
    pub(crate) fn import_fols(&mut self, mut paths: Vec<PathBuf>) {
        if self.db.is_none() {
            return self.error("请先打开素材库");
        }
        let root = self.library.root.clone();
        let local = self.library.assets.clone();
        let done = self.done.clone();
        std::thread::spawn(move || {
            if paths.is_empty() {
                let Some(path) = dialog().pick_file() else {
                    return;
                };
                paths.push(path)
            }
            for path in paths {
                let result = external::directory()
                    .context("画布缓存不可用")
                    .and_then(|dir| {
                        fs::create_dir_all(&dir)?;
                        ensure!(
                            !dir.canonicalize()?.starts_with(root.canonicalize()?),
                            "画布缓存不能位于素材库内"
                        );
                        load(&path, &dir, &local)
                    });
                let root = root.clone();
                let task: Completion = Box::new(move |s, _| {
                    if s.library.root != root {
                        return;
                    }
                    let Some(db) = &s.db else { return };
                    let providers = s.ai.providers.iter().map(|p| p.id.clone()).collect();
                    match result.and_then(|pending| {
                        let count = pending.missing;
                        commit(db, pending, &providers).map(|v| (v, count))
                    }) {
                        Ok(((id, name), count)) => {
                            s.boards();
                            s.open_board(id);
                            s.show_message(notice(format!("已导入画布「{name}」"), count));
                        }
                        Err(e) => s.error(format!("导入画布失败：{e}")),
                    }
                });
                if done
                    .send(Box::new(move |s, cx| s.apply_when_idle(task, cx)))
                    .is_err()
                {
                    break;
                }
            }
        });
    }
}

#[cfg(test)]
mod tests;
