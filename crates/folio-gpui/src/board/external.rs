use super::*;
use anyhow::{Context as _, Result, ensure};
use folio_core::clip::Clip;
use std::{
    fs,
    path::{Path, PathBuf},
};

fn supported(p: &Path) -> bool {
    p.extension().and_then(|v| v.to_str()).is_some_and(|e| {
        matches!(
            folio_core::scanner::classify_extension(e).0,
            "video" | "image"
        )
    })
}
pub(crate) fn external(i: &BoardItem) -> bool {
    i.asset_id.is_none()
        && matches!(
            i.kind.as_str(),
            "image" | "video" | "doc" | "audio" | "model3d" | "project"
        )
}
pub(super) fn directory() -> Option<PathBuf> {
    media::cache_child("board-external")
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Source {
    #[serde(default)]
    portable: bool,
    #[serde(default)]
    note: String,
    #[serde(default)]
    palette: Vec<String>,
    #[serde(default)]
    source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    clip: Option<Clip>,
    #[serde(default)]
    format: String,
    file: String,
    name: String,
    width: Option<u32>,
    height: Option<u32>,
    bytes: u64,
    duration: Option<f64>,
    fps: Option<String>,
    codec: Option<String>,
}
pub(super) fn portable_source(asset: &super::archive::Entry, file: String) -> Result<String> {
    Ok(serde_json::to_string(&Source {
        file,
        format: asset.format.clone(),
        name: asset.name.clone(),
        bytes: asset.bytes,
        width: asset.width,
        height: asset.height,
        duration: asset.duration,
        fps: asset.fps.clone(),
        codec: asset.codec.clone(),
        portable: true,
        note: asset.note.clone(),
        palette: asset.palette.clone(),
        source_url: asset.source_url.clone(),
        prompt: asset.prompt.clone(),
        clip: None,
    })?)
}
impl Source {
    fn asset(self, dir: &Path, kind: &str) -> Option<Arc<Asset>> {
        let p = Path::new(&self.file);
        let id = uuid::Uuid::parse_str(p.file_stem()?.to_str()?).ok()?;
        let ext = p.extension()?.to_str()?;
        if self.file != format!("{id}.{ext}")
            || !(1..=16).contains(&ext.len())
            || !ext.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return None;
        }
        let format = if !self.format.is_empty() {
            self.format
        } else if ext.eq_ignore_ascii_case("blob") {
            "FILE".into()
        } else {
            folio_core::scanner::classify_extension(ext).1
        };
        let name = if self.name.is_empty() {
            "未命名素材".into()
        } else {
            self.name
        };
        let mut a = media::local_record(&dir.join(p), name, kind, format, self.bytes);
        a.note = self.note;
        a.palette = self.palette;
        a.source_url = self.source_url;
        if let Some(clip) = self.clip {
            a.note = clip.note();
            a.palette = folio_core::clip::clean_palette(&clip.palette);
            a.source_url = Some(clip.image_url);
        }
        a.width = self.width;
        a.height = self.height;
        a.duration_sec = self.duration;
        a.fps = self.fps;
        a.codec = self.codec;
        Some(Arc::new(a))
    }
}
pub(crate) fn resolve(i: &BoardItem, lib: &Library) -> Option<Arc<Asset>> {
    resolve_in(i, lib, directory)
}
pub(super) fn resolve_in(
    i: &BoardItem,
    lib: &Library,
    dir: impl FnOnce() -> Option<PathBuf>,
) -> Option<Arc<Asset>> {
    if let Some(id) = &i.asset_id {
        return lib.assets.iter().find(|a| &a.id == id).cloned();
    }
    if !external(i) {
        return None;
    }
    serde_json::from_str::<Source>(&i.note_text)
        .ok()?
        .asset(&dir()?, &i.kind)
}
pub(super) fn cached_asset(i: &BoardItem) -> Option<Arc<Asset>> {
    serde_json::from_str::<Source>(&i.note_text)
        .ok()?
        .asset(&directory()?, &i.kind)
}

enum Input {
    Files(Vec<PathBuf>),
    Bitmap(image::RgbaImage),
    Text(String),
}
fn clipboard() -> Result<Input> {
    let mut c = arboard::Clipboard::new()?;
    // arboard's Windows guard reads CF_HDROP through clipboard-win and closes on drop.
    if let Ok(paths) = c.get().file_list()
        && !paths.is_empty()
    {
        return Ok(Input::Files(paths));
    }
    if let Ok(img) = c.get_image() {
        return Ok(Input::Bitmap(
            image::RgbaImage::from_raw(
                img.width.try_into()?,
                img.height.try_into()?,
                img.bytes.into_owned(),
            )
            .context("剪贴板图片无效")?,
        ));
    }
    let text = c
        .get_text()
        .ok()
        .filter(|s| !s.trim().is_empty())
        .context("剪贴板没有图片、视频或文字")?;
    Ok(Input::Text(text))
}
pub(super) fn item(kind: &str, text: String, width: f64, height: f64) -> BoardItem {
    BoardItem {
        id: uuid::Uuid::new_v4().to_string(),
        kind: kind.into(),
        asset_id: None,
        x: 0.,
        y: 0.,
        width,
        height,
        z_index: 0,
        flip_x: false,
        flip_y: false,
        grayscale: false,
        crop_json: (kind == "note").then(super::notes::default_json),
        grade_json: None,
        depth_json: None,
        note_text: text,
    }
}
pub(super) fn note(text: String) -> BoardItem {
    let (width, height) = super::notes::initial_size(&text);
    item("note", text, width, height)
}
fn stage(
    dir: &Path,
    name: String,
    write: impl FnOnce(&mut fs::File) -> Result<()>,
) -> Result<BoardItem> {
    let ext = Path::new(&name)
        .extension()
        .and_then(|s| s.to_str())
        .context("未知格式")?;
    ensure!(supported(Path::new(&name)), "仅支持图片和视频");
    let file = format!("{}.{}", uuid::Uuid::new_v4(), ext);
    let mut tmp = tempfile::Builder::new()
        .suffix(&format!(".{ext}"))
        .tempfile_in(dir)?;
    write(tmp.as_file_mut())?;
    let a = media::local_asset(tmp.path(), name)?;
    let (width, height) = initial_size(&a);
    let meta = Source {
        prompt: None,
        clip: None,
        portable: false,
        format: String::new(),
        note: String::new(),
        palette: vec![],
        source_url: None,
        file: file.clone(),
        name: a.name,
        width: a.width,
        height: a.height,
        bytes: a.size_bytes,
        duration: a.duration_sec,
        fps: a.fps,
        codec: a.codec,
    };
    tmp.persist_noclobber(dir.join(file))?;
    Ok(item(
        &a.file_type,
        serde_json::to_string(&meta)?,
        width,
        height,
    ))
}
fn prepare(input: Input, dir: Option<&Path>, root: &Path) -> Result<(Vec<BoardItem>, usize)> {
    if let Input::Text(t) = input {
        return Ok((vec![note(t)], 0));
    }
    let dir = dir.context("缓存目录不可用")?;
    fs::create_dir_all(dir)?;
    ensure!(
        !dir.canonicalize()?.starts_with(root.canonicalize()?),
        "缓存目录不能位于素材库内"
    );
    match input {
        Input::Files(paths) => {
            let total = paths.len();
            let mut items = vec![];
            for path in paths {
                if !supported(&path) || !path.is_file() {
                    continue;
                }
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if let Ok(i) = stage(dir, name, |out| {
                    let mut src = fs::File::open(path)?;
                    let n = std::io::copy(&mut src, out)?;
                    ensure!(n == src.metadata()?.len(), "复制不完整");
                    Ok(())
                }) {
                    items.push(i);
                }
            }
            let skipped = total - items.len();
            Ok((items, skipped))
        }
        Input::Bitmap(img) => Ok((
            vec![stage(
                dir,
                format!(
                    "Pasted-{}.png",
                    chrono::Local::now().format("%Y%m%d-%H%M%S")
                ),
                |out| Ok(img.write_to(out, image::ImageFormat::Png)?),
            )?],
            0,
        )),
        Input::Text(_) => unreachable!(),
    }
}
pub(crate) fn preserve(root: &Path, asset: &Asset, note: &str) -> Result<String, String> {
    let dir = directory().ok_or("找不到画布缓存目录")?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if dir
        .canonicalize()
        .map_err(|e| e.to_string())?
        .starts_with(root.canonicalize().map_err(|e| e.to_string())?)
    {
        return Err("画布缓存不能放在待删除的素材库内".into());
    }
    preserve_in(&dir, asset, note).map_err(|e| format!("无法保留画布副本，未执行删除：{e}"))
}
fn preserve_in(dir: &Path, asset: &Asset, note: &str) -> Result<String> {
    fs::create_dir_all(dir)?;
    if let Some(a) = serde_json::from_str::<Source>(note)
        .ok()
        .and_then(|s| s.asset(dir, &asset.file_type))
    {
        let path = Path::new(&a.abs_path);
        if !path.is_symlink() && path.is_file() && path.metadata()?.len() == a.size_bytes {
            return Ok(note.into());
        }
    }
    // Preserve library media without re-decoding it. External drag-in remains image/video only.
    let path = Path::new(&asset.abs_path);
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("bin");
    let file = format!("{}.{}", uuid::Uuid::new_v4(), ext);
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    let mut input = fs::File::open(path)?;
    let bytes = input.metadata()?.len();
    ensure!(
        std::io::copy(&mut input, &mut tmp)? == bytes,
        "文件复制不完整"
    );
    tmp.as_file().sync_all()?;
    let source = Source {
        prompt: None,
        clip: None,
        portable: false,
        format: String::new(),
        note: String::new(),
        palette: vec![],
        source_url: None,
        file: file.clone(),
        name: asset.name.clone(),
        width: asset.width,
        height: asset.height,
        bytes,
        duration: asset.duration_sec,
        fps: asset.fps.clone(),
        codec: asset.codec.clone(),
    };
    let note = serde_json::to_string(&source)?;
    ensure!(
        source.asset(dir, &asset.file_type).is_some(),
        "画布副本格式无效"
    );
    tmp.persist_noclobber(dir.join(file))?;
    Ok(note)
}
fn output_links(b: &Board, id: &str, asset: &str) -> Vec<(String, String)> {
    b.items
        .iter()
        .filter(|i| external(i) && cached_asset(i).is_some_and(|a| a.id == id))
        .map(|i| (i.id.clone(), asset.to_owned()))
        .collect()
}
fn upgrade(b: &mut Board, links: &[(String, String)]) {
    for (id, asset) in links {
        if let Some(i) = b.items.iter_mut().find(|i| i.id == *id && external(i)) {
            i.asset_id = Some(asset.clone());
        }
    }
}
impl Studio {
    pub(crate) fn receive_clip(&mut self, board: &str, mut i: BoardItem) -> Result<Value, String> {
        let b = self
            .board
            .active
            .as_mut()
            .filter(|b| b.id == board)
            .ok_or("画布已切换，请重试")?;
        let size = self.board.region.get().size;
        let (x, y) = self.board.view.world((
            f32::from(size.width) as f64 / 2.,
            f32::from(size.height) as f64 / 2.,
        ));
        (i.x, i.y) = nodes::vacant(b, x - i.width / 2., y - i.height / 2., i.width, i.height);
        i.z_index = b.items.last().map_or(0, |v| v.z_index.saturating_add(1));
        let clip = serde_json::from_str::<Source>(&i.note_text)
            .map_err(|e| e.to_string())?
            .clip
            .ok_or("缺少剪藏信息")?;
        let id = i.id.clone();
        b.recipes.push(folio_core::models::BoardNode {
            id: id.clone(),
            x: i.x,
            y: i.y,
            prompt: clip.prompt,
            ..Default::default()
        });
        b.items.push(i);
        if let Err(e) = self.try_save_board() {
            if let Some(b) = &mut self.board.active {
                b.items.retain(|i| i.id != id);
                b.recipes.retain(|r| r.id != id);
            }
            return Err(format!("画布保存失败：{e}"));
        }
        Ok(json!({"target":"active_board","itemId":id,"message":"已直投到当前画布"}))
    }
    pub(crate) fn stage_board(&mut self, paths: Option<Vec<PathBuf>>, w: &Window) {
        let st = &self.board;
        let Some(b) = &st.active else { return };
        let id = b.id.clone();
        let bounds = st.region.get();
        let pos = w.mouse_position();
        let local = if bounds.contains(&pos) {
            st.local(pos)
        } else {
            (
                f32::from(bounds.size.width) as f64 / 2.,
                f32::from(bounds.size.height) as f64 / 2.,
            )
        };
        let (x, y) = st.view.world(local);
        let root = self.library.root.clone();
        let dir = directory();
        self.background(
            move || {
                let input = match paths {
                    Some(v) => Input::Files(v),
                    None => clipboard().map_err(|e| e.to_string())?,
                };
                prepare(input, dir.as_deref(), &root).map_err(|e| format!("画布粘贴失败 · {e}"))
            },
            move |s, (items, skipped), cx| {
                let Some(b) = s.board.active.as_mut().filter(|b| b.id == id) else {
                    return;
                };
                if skipped > 0 {
                    s.toast = Some((
                        "已跳过目录、不支持或无法读取的文件",
                        std::time::Instant::now(),
                    ));
                }
                if items.is_empty() {
                    return;
                }
                s.board.graph.dismiss();
                s.board.selected = Default::default();
                s.board.grading = None;
                let mut items = items;
                for i in &mut items {
                    super::notes::inherit(i, s.note_style.as_deref());
                    super::notes::fit(i, s.board.view.k, None, cx);
                }
                let mut left = row_start(x, items.iter().map(|i| i.width));
                for mut i in items {
                    i.x = left;
                    i.y = y - i.height / 2.;
                    left += i.width + 24.;
                    i.z_index = b.items.last().map_or(0, |v| v.z_index + 1);
                    s.board.selected.ids.insert(i.id.clone());
                    s.board.selected.current = Some(i.id.clone());
                    b.items.push(i);
                }
                s.save_board();
            },
        );
    }
    pub(crate) fn output_prompt(&self, a: &Asset) -> Option<String> {
        if !a.relative_path.is_empty() {
            return None;
        }
        let board = self.board.active.as_ref().and_then(|b| {
            b.items.iter().filter(|i| external(i)).find_map(|i| {
                if cached_asset(i)?.id != a.id {
                    return None;
                }
                board_prompt(b, i)
            })
        });
        if board.as_ref().is_some_and(|p| !p.trim().is_empty()) {
            return board;
        }
        self.agent.prompt_for(&a.id).or(board)
    }
    pub(crate) fn import_output(&mut self, a: &Asset) {
        let Some(prompt) = self.output_prompt(a) else {
            return;
        };
        let id = a.id.clone();
        if !self.agent.importing.insert(id.clone()) {
            return;
        }
        let root = self.library.root.clone();

        let clip = self.board.active.as_ref().and_then(|b| {
            b.items.iter().filter(|i| external(i)).find_map(|i| {
                let src = serde_json::from_str::<Source>(&i.note_text).ok()?;
                (Path::new(&a.abs_path).file_name()? == std::ffi::OsStr::new(&src.file))
                    .then_some(src.clip)
                    .flatten()
            })
        });
        let path = a.abs_path.clone();
        let queue = self.services.queue.clone();
        let done = self.done.clone();
        std::thread::spawn(move || {
            let result = fs::read(&path)
                .map_err(|e| e.to_string())
                .and_then(|bytes| queue.import_generated(root.clone(), &id, &prompt, bytes, clip));
            let result = result.and_then(|asset| {
                let file = Path::new(&path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .ok_or("缓存名称无效")?;
                VaultDb::open(&root.join(".folio/folio.db"))?.link_staged_image(file, &asset.id)?;
                Ok(asset)
            });
            let task: Completion = Box::new(move |s, _| {
                if s.library.root != root {
                    return;
                }
                s.agent.importing.remove(&id);
                let asset = match result {
                    Ok(a) => Arc::new(a),
                    Err(e) => {
                        s.error(e);
                        return;
                    }
                };
                s.agent.imported(&id, &asset);
                s.save_agent();
                if let Some(view) = &mut s.lightbox {
                    view.imported(&id, &asset);
                }
                if let Some(b) = &mut s.board.active {
                    let links = output_links(b, &id, &asset.id);
                    if !links.is_empty() {
                        upgrade(b, &links);
                        s.save_board();
                    }
                }
                s.send(Command::Refresh);
                s.toast = Some(("已导入素材库".into(), std::time::Instant::now()));
            });
            let _ = done.send(Box::new(move |s, cx| s.apply_when_idle(task, cx)));
        });
    }
    pub(super) fn import_external(&mut self) {
        let Some(b) = &self.board.active else { return };
        let board = b.id.clone();
        let mut jobs = vec![];
        let mut outputs = vec![];
        for i in b
            .items
            .iter()
            .filter(|i| external(i) && self.board.selected.ids.contains(&i.id))
        {
            if let Some(a) = resolve(i, &self.library) {
                let portable =
                    serde_json::from_str::<Source>(&i.note_text).is_ok_and(|s| s.portable);
                if !portable && a.file_type == "image" && self.output_prompt(&a).is_some() {
                    outputs.push(a)
                } else {
                    jobs.push((
                        i.id.clone(),
                        PathBuf::from(&a.abs_path),
                        a.name.clone(),
                        import_note(b, i, &a),
                        a.palette.clone(),
                    ));
                }
            }
        }
        for a in outputs {
            self.import_output(&a);
        }
        if !jobs.is_empty() {
            self.send(Command::BoardImport(board, jobs));
        }
    }
    pub(crate) fn imported_board(&mut self, id: String, links: Vec<(String, String)>) {
        if let Some(b) = self.board.active.as_mut().filter(|b| b.id == id) {
            upgrade(b, &links);
            self.save_board();
        } else if let Some(db) = &self.db
            && let Ok(mut b) = db.get_board_detail(id)
        {
            upgrade(&mut b, &links);
            if let Err(e) = db.save_board_state(b) {
                self.error(e);
                return;
            }
        }
        self.toast = Some(("已导入素材库", std::time::Instant::now()));
    }
}

#[core::prelude::v1::test]
fn routing_and_visibility() {
    for path in ["a.MOV", "b.mp4", "c.JpEg", "d.WEBM"] {
        assert!(supported(Path::new(path)))
    }
    for path in ["folder", "video.mov.exe", "x.txt"] {
        assert!(!supported(Path::new(path)))
    }
    let t = prepare(Input::Text("原文\n第二行".into()), None, Path::new("."))
        .unwrap()
        .0
        .pop()
        .unwrap();
    assert_eq!(t.kind, "note");
    assert_eq!(t.note_text, "原文\n第二行");
    assert!(!external(&t));
    assert!(!external(&item("stroke", String::new(), 1., 1.)));
    for kind in ["image", "video"] {
        let mut i = item(kind, String::new(), 1., 1.);
        assert!(external(&i));
        i.asset_id = Some("library".into());
        assert!(!external(&i));
    }
}

#[core::prelude::v1::test]
fn staged_media_roundtrip_and_import() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    let dir = tmp.path().join("cache/board-external");
    fs::create_dir_all(root.join(".folio")).unwrap();
    let db = VaultDb::open(&root.join(".folio/folio.db")).unwrap();
    let src = tmp.path().join("original.png");
    let movie = tmp.path().join("sample.mp4");
    let pixels = image::RgbaImage::from_pixel(30, 20, image::Rgba([80, 20, 15, 255]));
    pixels.save(&src).unwrap();
    fs::write(&movie, b"video fixture").unwrap();
    let (mut items, skipped) = prepare(
        Input::Files(vec![src.clone(), movie.clone(), root.clone()]),
        Some(&dir),
        &root,
    )
    .unwrap();
    assert_eq!(skipped, 1);
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(external));
    let (bitmap, _) = prepare(Input::Bitmap(pixels.clone()), Some(&dir), &root).unwrap();
    let source = |i: &BoardItem| {
        serde_json::from_str::<Source>(&i.note_text)
            .unwrap()
            .asset(&dir, &i.kind)
            .unwrap()
    };
    assert_eq!(
        image::open(&source(&bitmap[0]).abs_path)
            .unwrap()
            .into_rgba8(),
        pixels
    );
    assert_eq!(
        fs::read(&source(&items[1]).abs_path).unwrap(),
        b"video fixture"
    );
    assert!(db.list_assets().unwrap().is_empty());
    assert!(!root.join("original.png").exists());
    let i = &mut items[0];
    i.x = -5.;
    i.y = 7.;
    i.flip_x = true;
    i.flip_y = true;
    i.grayscale = true;
    i.crop_json = Some(r#"{"x":0,"y":0,"w":0.5,"h":1}"#.into());
    i.grade_json = Some(r#"{"exposure":1}"#.into());
    i.depth_json = Some(r#"{"enabled":true,"view":"Original","model":"Large"}"#.into());
    let out = depth::collage_pixels(source(i), i.clone(), None, false).unwrap();
    assert_eq!(out.dimensions(), (15, 20));
    assert_eq!(out[(0, 0)][0], out[(0, 0)][1]);
    assert_eq!(
        depth::DepthParams::parse(i.depth_json.as_deref()).model,
        depth::DepthModel::Large
    );
    let frame = depth::collage_pixels(
        source(&items[1]),
        items[1].clone(),
        Some(video::Frame::test_frame(0.)),
        false,
    )
    .unwrap();
    assert_eq!(frame.dimensions(), (1, 1));
    let id = db.create_board("demo".into()).unwrap();
    let mut b = db.get_board_detail(id.clone()).unwrap();
    b.items = items.clone();
    db.save_board_state(b).unwrap();
    let mut b = db.get_board_detail(id.clone()).unwrap();
    assert_eq!(b.items, items);
    fs::write(root.join("original.png"), b"keep").unwrap();
    for prompt in ["节点", "Agent", "分镜", ""] {
        let image = stage_prompt(&dir, &root, &fs::read(&src).unwrap(), prompt).unwrap();
        assert_eq!(
            stored_prompt(&image).as_deref(),
            (!prompt.is_empty()).then_some(prompt)
        );
    }
    b.recipes.push(folio_core::models::BoardNode {
        id: items[0].id.clone(),
        prompt: "旧配方".into(),
        ..Default::default()
    });
    let jobs = items
        .iter()
        .map(|i| {
            let a = source(i);
            (
                i.id.clone(),
                PathBuf::from(&a.abs_path),
                a.name.clone(),
                board_prompt(&b, i).unwrap_or_else(|| a.note.clone()),
                a.palette.clone(),
            )
        })
        .collect();
    let links = backend::import_board_files(&root, &db, jobs, |_| {}).unwrap();
    assert_eq!(db.get_asset(&links[0].1).unwrap().unwrap().note, "旧配方");
    assert!(db.get_asset(&links[1].1).unwrap().unwrap().note.is_empty());
    let file = serde_json::from_str::<Source>(&items[0].note_text)
        .unwrap()
        .file;
    assert_eq!(db.link_staged_image(&file, &links[0].1).unwrap(), 1);
    assert_eq!(db.link_staged_image(&file, &links[0].1).unwrap(), 0);
    assert_eq!(
        db.get_board_detail(id.clone()).unwrap().items[0]
            .asset_id
            .as_ref(),
        Some(&links[0].1)
    );
    upgrade(&mut b, &links);
    for (i, (_, asset)) in items.iter_mut().zip(&links) {
        i.asset_id = Some(asset.clone());
    }
    db.save_board_state(b).unwrap();
    assert_eq!(db.get_board_detail(id.clone()).unwrap().items, items);
    let ids: Vec<_> = links.iter().map(|p| p.1.clone()).collect();
    assert_eq!(db.boards_using_assets(&ids).unwrap(), 1);
    let a = db.get_asset(&ids[0]).unwrap().unwrap();
    let mut missing = a.clone();
    missing.abs_path = tmp.path().join("gone.png").display().to_string();
    assert!(preserve_in(&dir, &missing, "").is_err());
    assert_eq!(
        preserve_in(&dir, &missing, &items[0].note_text).unwrap(),
        items[0].note_text
    );
    let copied = preserve_in(&dir, &a, "").unwrap();
    assert_ne!(copied, items[0].note_text);
    let cached = serde_json::from_str::<Source>(&copied)
        .unwrap()
        .asset(&dir, "image")
        .unwrap();
    assert_eq!(fs::read(&cached.abs_path).unwrap(), fs::read(&src).unwrap());
    db.detach_board_items_for_assets(&ids, |id, note| {
        preserve_in(&dir, &db.get_asset(id)?.unwrap(), note).map_err(|e| e.to_string())
    })
    .unwrap();
    for i in &mut items {
        i.asset_id = None;
    }
    assert_eq!(db.get_board_detail(id).unwrap().items, items);
    assert_eq!(fs::read(root.join("original.png")).unwrap(), b"keep");
    assert_eq!(
        fs::read(root.join("original (1).png")).unwrap(),
        fs::read(src).unwrap()
    );
    assert_eq!(db.list_assets().unwrap().len(), 2);
}

pub(super) fn stored_prompt(i: &BoardItem) -> Option<String> {
    serde_json::from_str::<Source>(&i.note_text)
        .ok()?
        .prompt
        .filter(|p| !p.trim().is_empty())
}
pub(super) fn import_note(b: &Board, i: &BoardItem, a: &Asset) -> String {
    let mut lines = vec![a.note.clone()];
    if let Some(prompt) = board_prompt(b, i)
        && !prompt.is_empty()
        && !a.note.contains(&prompt)
    {
        lines.push(prompt)
    }
    if let Some(url) = &a.source_url
        && !a.note.contains(url)
    {
        lines.push(format!("原图 {url}"))
    }
    lines.retain(|s| !s.is_empty());
    lines.join("\n")
}
fn board_prompt(b: &Board, i: &BoardItem) -> Option<String> {
    match b.recipes.iter().find(|n| n.id == i.id) {
        Some(recipe) => Some(super::nodes::recipe_prompt(b, i, recipe)),
        None => stored_prompt(i),
    }
}
pub(super) fn generated(root: &Path, bytes: &[u8], prompt: &str) -> Result<BoardItem, String> {
    let dir = directory().ok_or("画布缓存目录不可用")?;
    stage_prompt(&dir, root, bytes, prompt).map_err(|e| format!("暂存成图失败：{e}"))
}
pub(super) fn stage_generated(dir: &Path, root: &Path, bytes: &[u8]) -> Result<BoardItem> {
    stage_prompt(dir, root, bytes, "")
}
pub(super) fn stage_prompt(
    dir: &Path,
    root: &Path,
    bytes: &[u8],
    prompt: &str,
) -> Result<BoardItem> {
    use std::io::Write;
    fs::create_dir_all(dir)?;
    ensure!(
        !dir.canonicalize()?.starts_with(root.canonicalize()?),
        "画布缓存不能位于素材库内"
    );
    let format = image::guess_format(bytes)?;
    let ext = format.extensions_str().first().context("图片格式未知")?;
    let name = format!(
        "Folio-{}-{}.{}",
        chrono::Local::now().format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..6],
        ext
    );
    let mut item = stage(dir, name, |out| {
        out.write_all(bytes)?;
        out.sync_all()?;
        Ok(())
    })?;
    if !prompt.trim().is_empty() {
        let mut src: Source = serde_json::from_str(&item.note_text)?;
        src.prompt = Some(prompt.trim().to_owned());
        item.note_text = serde_json::to_string(&src)?;
    }
    Ok(item)
}

pub(crate) fn stage_clip(
    dir: &Path,
    root: &Path,
    mut clip: Clip,
    bytes: &[u8],
) -> Result<BoardItem> {
    let mut i = stage_generated(dir, root, bytes)?;
    let mut src: Source = serde_json::from_str(&i.note_text)?;
    let ext = Path::new(&src.file)
        .extension()
        .and_then(|e| e.to_str())
        .context("图片格式未知")?;
    src.name = format!("{}.{ext}", folio_core::clip::clip_stem(&clip));
    clip.folder_id.clear();
    clip.target = folio_core::clip::Target::Library;
    clip.palette = folio_core::clip::clean_palette(&clip.palette);
    src.clip = Some(clip);
    i.note_text = serde_json::to_string(&src)?;
    Ok(i)
}
#[core::prelude::v1::test]
fn direct_clip_stays_external() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("vault");
    fs::create_dir(&root).unwrap();
    let dir = tmp.path().join("board-external");
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(16, 9)
        .write_to(&mut buf, image::ImageFormat::Png)
        .unwrap();
    assert!(stage_clip(&root.join("bad"), &root, Clip::default(), buf.get_ref()).is_err());
    fs::remove_dir(root.join("bad")).unwrap();
    let i = stage_clip(
        &dir,
        &root,
        Clip {
            title: "test".into(),
            prompt: "sky".into(),
            author: "artist".into(),
            source_site: "MidLibrary".into(),
            palette: vec!["#cc625a".into()],
            ..Default::default()
        },
        buf.get_ref(),
    )
    .unwrap();
    let a = serde_json::from_str::<Source>(&i.note_text)
        .unwrap()
        .asset(&dir, "image")
        .unwrap();
    assert!(i.asset_id.is_none() && Path::new(&a.abs_path).is_file());
    assert!(a.note.contains("Prompt sky") && a.note.contains("artist"));
    assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
    let db = VaultDb::open(&root.join(".folio/folio.db")).unwrap();
    let id = db.create_board("clip".into()).unwrap();
    let mut board = db.get_board_detail(id.clone()).unwrap();
    board.items.push(i.clone());
    db.save_board_state(board.clone()).unwrap();
    board.items.push(i);
    assert!(db.save_board_state(board).is_err());
    let saved = db.get_board_detail(id).unwrap();
    assert_eq!(saved.items.len(), 1);
    let source: Source = serde_json::from_str(&saved.items[0].note_text).unwrap();
    let clip = source.clip.unwrap();
    assert_eq!(clip.prompt, "sky");
    assert_eq!(clip.palette, ["#cc625a"]);
    let jobs = vec![(
        saved.items[0].id.clone(),
        PathBuf::from(&a.abs_path),
        a.name.clone(),
        a.note.clone(),
        a.palette.clone(),
    )];
    let links = backend::import_board_files(&root, &db, jobs, |_| {}).unwrap();
    let imported = db.get_asset(&links[0].1).unwrap().unwrap();
    assert_eq!(imported.palette, clip.palette);
    assert!(imported.note.contains("Prompt sky"));
}

#[core::prelude::v1::test]
fn cache_path_is_strict_but_name_is_metadata() {
    let id = uuid::Uuid::new_v4();
    let resolve = |file: String| {
        serde_json::from_value::<Source>(json!({"file":file,"name":"../a:b","bytes":0}))
            .unwrap()
            .asset(Path::new("."), "image")
    };
    for file in [
        format!("../{id}.png"),
        format!("{id}.a.b"),
        format!("{id}.a-"),
        format!("{id}.{}", "x".repeat(17)),
        format!("{id}."),
        "bad.png".into(),
    ] {
        assert!(resolve(file).is_none());
    }
    let a = resolve(format!("{id}.blob")).unwrap();
    assert_eq!(a.name, "../a:b");
    assert_eq!(a.format, "FILE");
}
