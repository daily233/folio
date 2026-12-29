//! Local-only derivatives. Publish under the runtime lock, never while decoding a large original.
use crate::models::Asset;
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageFormat};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Cursor, Write},
    path::{Path, PathBuf},
};

const EDGE: u32 = 480;
fn enabled_default() -> bool {
    true
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Config {
    thumbnail_cache_dir: PathBuf,
    #[serde(default = "enabled_default")]
    enabled: bool,
}

#[derive(Default)]
struct Index {
    modified: Option<std::time::SystemTime>,
    by_id: HashMap<String, Vec<PathBuf>>,
}

struct Cache {
    index: RefCell<Index>,
    config: Config,
    file: PathBuf,
    // A clear or directory change invalidates pending image encodes.
    generation: uuid::Uuid,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    #[serde(flatten)]
    config: Config,
    pub count: u64,
    pub size_bytes: u64,
}

fn overlaps(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

fn directory(path: &Path, root: &Path) -> io::Result<PathBuf> {
    if !path.is_absolute()
        || path
            .components()
            .any(|p| p == std::path::Component::ParentDir)
    {
        return Err(io::Error::other("请选择完整目录路径"));
    }
    let root = dunce::canonicalize(root)?;
    let existing = path
        .ancestors()
        .find(|p| p.exists())
        .ok_or_else(|| io::Error::other("目录不可用"))?;
    let resolved = dunce::canonicalize(existing)?.join(path.strip_prefix(existing).unwrap());
    if overlaps(&resolved, &root)
        || resolved
            .ancestors()
            .any(|p| p.join(".folio/folio.db").exists())
    {
        return Err(io::Error::other("缩略图缓存与资产库必须使用独立目录"));
    }
    fs::create_dir_all(path)?;
    let dir = dunce::canonicalize(path)?;
    if overlaps(&dir, &root) {
        return Err(io::Error::other("目录与资产库重叠"));
    }
    tempfile::NamedTempFile::new_in(&dir)?;
    Ok(dir)
}

fn persist(file: &Path, config: &Config) -> io::Result<()> {
    let dir = file
        .parent()
        .ok_or_else(|| io::Error::other("无配置目录"))?;
    fs::create_dir_all(dir)?;
    let mut json = match fs::read(file) {
        Ok(bytes) => serde_json::from_slice::<serde_json::Value>(&bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => serde_json::json!({}),
        Err(e) => return Err(e),
    };
    let map = json
        .as_object_mut()
        .ok_or_else(|| io::Error::other("配置格式错误"))?;
    map.insert(
        "thumbnailCacheDir".into(),
        serde_json::to_value(&config.thumbnail_cache_dir)?,
    );
    map.insert("enabled".into(), config.enabled.into());
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&tmp, &json)?;
    tmp.persist(file)?;
    Ok(())
}

impl Cache {
    pub fn load(install: &Path, app_config: &Path, root: &Path) -> Option<Self> {
        for file in [install.join("cache.config.json"), app_config.to_owned()] {
            let parent = file.parent()?;
            if parent.starts_with(root) {
                continue;
            }
            let saved = fs::read(&file)
                .ok()
                .and_then(|data| serde_json::from_slice::<Config>(&data).ok());
            let default = parent.join("cache/thumbnails");
            let path = saved
                .as_ref()
                .map(|c| c.thumbnail_cache_dir.as_path())
                .unwrap_or(&default);
            let Ok(dir) = directory(path, root).or_else(|_| directory(&default, root)) else {
                continue;
            };
            let config = Config {
                thumbnail_cache_dir: dir,
                enabled: saved.is_none_or(|c| c.enabled),
            };
            if persist(&file, &config).is_ok() {
                return Some(Self {
                    index: RefCell::default(),
                    file,
                    config,
                    generation: uuid::Uuid::new_v4(),
                });
            }
        }
        None
    }
    pub fn dir(&self) -> &Path {
        &self.config.thumbnail_cache_dir
    }
    pub fn enabled(&self) -> bool {
        self.config.enabled
    }
    pub fn change(&mut self, root: &Path, path: &Path, enabled: bool) -> io::Result<()> {
        let config = Config {
            thumbnail_cache_dir: directory(path, root)?,
            enabled,
        };
        persist(&self.file, &config)?;
        self.index = RefCell::default();
        let old = std::mem::replace(&mut self.config, config);
        self.generation = uuid::Uuid::new_v4();
        if old.thumbnail_cache_dir != self.dir() {
            // Retire generated files only. Never recursively delete a user-selected directory.
            visit_generated(&old.thumbnail_cache_dir, |p| fs::remove_file(p))?;
        }
        Ok(())
    }
    pub fn stats(&self) -> io::Result<Stats> {
        let mut stats = Stats {
            config: self.config.clone(),
            count: 0,
            size_bytes: 0,
        };
        visit_generated(self.dir(), |p| {
            stats.count += 1;
            stats.size_bytes += p.metadata()?.len();
            Ok(())
        })?;
        Ok(stats)
    }
    pub fn clear(&mut self) -> io::Result<()> {
        self.generation = uuid::Uuid::new_v4();
        self.index = RefCell::default();
        visit_generated(self.dir(), |p| fs::remove_file(p))
    }
    fn path(&self, key: &str, ext: &str) -> PathBuf {
        self.dir().join(format!("{key}.{ext}"))
    }
    fn hit(&self, key: &str) -> Option<PathBuf> {
        ["jpg", "png"]
            .into_iter()
            .map(|ext| self.path(key, ext))
            .find(|p| p.symlink_metadata().is_ok_and(|m| m.is_file()))
    }
    fn write(&self, id: &str, key: &str, small: &Small) -> io::Result<PathBuf> {
        if dunce::canonicalize(self.dir())? != self.dir() {
            return Err(io::Error::other("缓存目录已变化"));
        }
        // Re-index only after external changes, instead of rescanning the folder per image.
        let mut index = self.index.borrow_mut();
        let modified = self.dir().metadata()?.modified().ok();
        if modified.is_none() || modified != index.modified {
            index.by_id.clear();
            visit(self.dir(), |id, path| {
                index
                    .by_id
                    .entry(id.to_owned())
                    .or_default()
                    .push(path.to_owned());
                Ok(())
            })?;
        }
        index.modified = None;
        let dest = self.path(key, small.ext);
        let mut tmp = tempfile::NamedTempFile::new_in(self.dir())?;
        tmp.write_all(&small.bytes)?;
        if let Some(old) = index.by_id.remove(id) {
            for path in old {
                if path.exists() {
                    fs::remove_file(path)?;
                }
            }
        }
        tmp.persist(&dest)?;
        index.by_id.insert(id.to_owned(), vec![dest.clone()]);
        index.modified = self.dir().metadata()?.modified().ok();
        Ok(dest)
    }
}

// A custom directory may already contain unrelated UUID-named photos. Only clear
// files produced by this cache. Legacy variants are retired by exact asset ID.
fn visit_generated(dir: &Path, mut f: impl FnMut(&Path) -> io::Result<()>) -> io::Result<()> {
    visit(dir, |_, path| {
        let name = path.file_name().unwrap().to_string_lossy();
        if let Some((stem, "jpg" | "png")) = name.rsplit_once('.') {
            if let Some((_, hash)) = stem.split_once('_') {
                if hash.len() == 16 && hash.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return f(path);
                }
            }
        }
        Ok(())
    })
}

fn visit(dir: &Path, mut f: impl FnMut(&str, &Path) -> io::Result<()>) -> io::Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    if dunce::canonicalize(dir)? != dir {
        return Err(io::Error::other("缓存目录已变化"));
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let Some((id, _)) = name.split_once(['_', '.']) else {
            continue;
        };
        if uuid::Uuid::parse_str(id).is_ok() && entry.file_type()?.is_file() {
            f(id, &entry.path())?
        }
    }
    Ok(())
}

fn remove_assets(cache: Option<&Cache>, covers: Option<&Path>, ids: &[&str]) -> io::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let ids = ids
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    if let Some(cache) = cache {
        cache.index.borrow_mut().modified = None;
        visit(cache.dir(), |id, p| {
            if ids.contains(id) {
                fs::remove_file(p)
            } else {
                Ok(())
            }
        })?;
    }
    if let Some(dir) = covers.filter(|p| p.is_dir()) {
        if dir.symlink_metadata()?.file_type().is_symlink() {
            return Err(io::Error::other("封面目录不能是链接"));
        }
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name();
            if name
                .to_string_lossy()
                .split_once('.')
                .is_some_and(|(id, _)| ids.contains(id))
                && entry.file_type()?.is_file()
            {
                fs::remove_file(entry.path())?
            }
        }
    }
    Ok(())
}

struct Small {
    ext: &'static str,
    bytes: Vec<u8>,
}
fn encode(img: DynamicImage, transparent: bool) -> Result<Small, String> {
    let img = if img.width().max(img.height()) > EDGE {
        img.thumbnail(EDGE, EDGE)
    } else {
        img
    };
    let mut bytes = Vec::new();
    let ext =
        if transparent && img.color().has_alpha() && img.to_rgba8().pixels().any(|p| p[3] < 255) {
            img.write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            "png"
        } else {
            JpegEncoder::new_with_quality(&mut bytes, 80)
                .encode_image(&img.to_rgb8())
                .map_err(|e| e.to_string())?;
            "jpg"
        };
    Ok(Small { ext, bytes })
}

fn fingerprint(a: &Asset, path: &Path) -> io::Result<String> {
    if uuid::Uuid::parse_str(&a.id).is_err() {
        return Err(io::Error::other("资产 ID 无效"));
    }
    let meta = path.metadata()?;
    let mut hash = DefaultHasher::new();
    (
        meta.len(),
        meta.modified().ok(),
        &a.cover_path,
        a.size_bytes,
        &a.modified_at,
    )
        .hash(&mut hash);
    Ok(format!("{}_{:016x}", a.id, hash.finish()))
}

use std::collections::HashSet;
use std::sync::Mutex;
struct Session {
    root: PathBuf,
    cache: Cache,
    removed: HashSet<String>,
    manual: HashMap<String, String>,
}
static ACTIVE: Mutex<Option<Session>> = Mutex::new(None);
pub static CONFIG_WRITE: Mutex<()> = Mutex::new(());
pub fn cache_directory() -> Option<PathBuf> {
    Some(ACTIVE.lock().ok()?.as_ref()?.cache.dir().to_owned())
}
pub fn initialize(root: &Path, install: &Path, app: &Path) {
    let mut state = ACTIVE.lock().unwrap();
    let _write = CONFIG_WRITE.lock().unwrap();
    *state = Cache::load(install, app, root).map(|cache| Session {
        root: root.into(),
        cache,
        removed: Default::default(),
        manual: Default::default(),
    });
}
pub(crate) fn remove(covers: Option<&Path>, ids: &[&str]) -> io::Result<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let mut state = ACTIVE.lock().unwrap();
    let active = state
        .as_mut()
        .filter(|s| Some(s.root.join(".folio/covers").as_path()) == covers);
    let cache = active.map(|s| {
        s.removed.extend(ids.iter().map(|id| id.to_string()));
        &s.cache
    });
    remove_assets(cache, covers, ids)
}
pub struct Info {
    pub dir: PathBuf,
    pub file: PathBuf,
    pub enabled: bool,
    pub stats: Stats,
}
pub enum Action {
    Inspect,
    Clear,
    Change(PathBuf, bool),
}
pub fn manage(root: &Path, action: Action) -> io::Result<Info> {
    let mut state = ACTIVE.lock().unwrap();
    let cache = &mut state
        .as_mut()
        .filter(|s| s.root == root)
        .ok_or_else(|| io::Error::other("未启用磁盘缓存"))?
        .cache;
    match action {
        Action::Inspect => (),
        Action::Change(path, on) => {
            let _lock = CONFIG_WRITE.lock().unwrap();
            cache.change(root, &path, on)?
        }
        Action::Clear => cache.clear()?,
    }
    Ok(Info {
        dir: cache.dir().into(),
        file: cache.file.clone(),
        enabled: cache.enabled(),
        stats: cache.stats()?,
    })
}
fn valid(session: &Session, a: &Asset) -> bool {
    session.cache.enabled()
        && Path::new(&a.abs_path).starts_with(&session.root)
        && !session.removed.contains(&a.id)
        && session
            .manual
            .get(&a.id)
            .is_none_or(|p| Some(p) == a.cover_path.as_ref())
}
fn source(a: &Asset) -> &Path {
    Path::new(if a.file_type == "video" {
        a.cover_path.as_ref().unwrap_or(&a.abs_path)
    } else {
        &a.abs_path
    })
}
pub fn thumbnail(a: &Asset, decode: impl FnOnce() -> Option<DynamicImage>) -> Option<DynamicImage> {
    let path = source(a);
    let key = fingerprint(a, path).ok();
    let snapshot = ACTIVE.lock().ok().and_then(|state| {
        let session = state.as_ref().filter(|s| valid(s, a))?;
        Some((session.cache.generation, session.cache.hit(key.as_ref()?)))
    });
    if let Some((_, Some(p))) = &snapshot {
        if let Ok(img) = image::open(p) {
            return Some(img);
        }
    }
    let img = decode()?;
    if let (Some((epoch, _)), Some(key)) = (snapshot, key) {
        if let Ok(small) = encode(
            img.thumbnail(EDGE.min(img.width()), EDGE.min(img.height())),
            a.file_type == "image",
        ) {
            if let Ok(state) = ACTIVE.lock() {
                if let Some(s) = state.as_ref().filter(|s| {
                    s.cache.generation == epoch
                        && valid(s, a)
                        && fingerprint(a, path).ok().as_ref() == Some(&key)
                }) {
                    let _ = s.cache.write(&a.id, &key, &small);
                }
            }
        }
    }
    Some(img)
}
pub fn set_cover(root: &Path, id: &str, image: image::RgbaImage) -> Result<String, String> {
    let db = crate::db::VaultDb::open(&root.join(".folio/folio.db"))?;
    let mut a = db.get_asset(id)?.ok_or("素材已移除")?;
    if a.file_type != "video" || uuid::Uuid::parse_str(id).is_err() {
        return Err("无效的视频".into());
    }
    let dir = root.join(".folio/covers");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if !dunce::canonicalize(&dir)
        .map_err(|e| e.to_string())?
        .starts_with(dunce::canonicalize(root).map_err(|e| e.to_string())?)
    {
        return Err("封面目录无效".into());
    }
    let path = dir.join(format!("{id}.{}.png", uuid::Uuid::new_v4()));
    let img = DynamicImage::ImageRgba8(image);
    let small = encode(img.clone(), false)?;
    img.save(&path).map_err(|e| e.to_string())?;
    let new = path.to_string_lossy().to_string();
    a.cover_path = Some(new.clone());
    let result = db.batch(|| {
        let old = db.get_asset(id)?.ok_or("素材已移除")?.cover_path;
        db.set_asset_cover(id, &new)?;
        let mut state = ACTIVE.lock().unwrap();
        if let Some(session) = state.as_mut().filter(|s| s.root == root) {
            if session.cache.enabled() {
                let key = fingerprint(&a, &path).map_err(|e| e.to_string())?;
                session
                    .cache
                    .write(id, &key, &small)
                    .map_err(|e| e.to_string())?;
            } else {
                remove_assets(Some(&session.cache), None, &[id]).map_err(|e| e.to_string())?
            }
            session.manual.insert(id.into(), new.clone());
        }
        Ok(old)
    });
    let old = result.inspect_err(|_| {
        let _ = fs::remove_file(&path);
    })?;
    if let Some(p) = old.map(PathBuf::from).filter(|p| p.parent() == Some(&dir)) {
        let _ = fs::remove_file(p);
    }
    Ok(new)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::VaultDb, scanner::scan_vault};
    #[test]
    fn transparent_and_opaque_thumbnails() {
        let png = encode(DynamicImage::new_rgba8(960, 540), true).unwrap();
        assert_eq!(png.ext, "png");
        assert_eq!(image::load_from_memory(&png.bytes).unwrap().width(), 480);
        let opaque = DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
            20,
            20,
            image::Rgba([100, 100, 100, 255]),
        ));
        assert_eq!(encode(opaque, true).unwrap().ext, "jpg");
    }
    #[test]
    fn config_directory_and_fingerprint() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        let db = VaultDb::open(&root.join(".folio/folio.db")).unwrap();
        let install = tmp.path().join("install");
        let app = tmp.path().join("user/app_config.json");
        let mut cache = Cache::load(&install, &app, &root).unwrap();
        assert!(install.join("cache.config.json").is_file());
        assert!(!app.exists());
        assert!(cache.change(&root, &root.join("nested"), true).is_err());
        let path = root.join("sample.jpg");
        DynamicImage::new_rgb8(60, 80).save(&path).unwrap();
        scan_vault(&root, &db).unwrap();
        let a = db.list_assets().unwrap().pop().unwrap();
        let first = fingerprint(&a, &path).unwrap();
        let small = encode(image::open(&path).unwrap(), false).unwrap();
        let old = cache.write(&a.id, &first, &small).unwrap();
        DynamicImage::new_rgb8(600, 800).save(&path).unwrap();
        let second = fingerprint(&a, &path).unwrap();
        assert_ne!(first, second);
        cache.write(&a.id, &second, &small).unwrap();
        assert!(!old.exists());
        let other = tmp.path().join("custom");
        cache.change(&root, &other, false).unwrap();
        let cache = Cache::load(&install, &app, &root).unwrap();
        assert!(!cache.enabled());
        assert_eq!(cache.dir(), dunce::canonicalize(other).unwrap());
    }
    #[test]
    fn cover_and_delete_lifecycle() {
        for mode in 0..3 {
            let tmp = tempfile::tempdir().unwrap();
            let root = tmp.path().join("vault");
            let db = VaultDb::open(&root.join(".folio/folio.db")).unwrap();
            let file = root.join("child/video.mp4");
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, b"test").unwrap();
            let blocked = tmp.path().join("readonly");
            fs::write(&blocked, b"x").unwrap();
            initialize(&root, &blocked, &tmp.path().join("user/app_config.json"));
            scan_vault(&root, &db).unwrap();
            let a = db.list_assets().unwrap().pop().unwrap();
            thumbnail(&a, || Some(DynamicImage::new_rgb8(800, 600))).unwrap();
            assert_eq!(thumbnail(&a, || panic!()).unwrap().width(), 480);
            let first = set_cover(&root, &a.id, image::RgbaImage::new(200, 100)).unwrap();
            let second = set_cover(&root, &a.id, image::RgbaImage::new(320, 180)).unwrap();
            assert!(!Path::new(&first).exists());
            thumbnail(&a, || Some(DynamicImage::new_rgb8(800, 600)));
            let updated = db.get_asset(&a.id).unwrap().unwrap();
            assert_eq!(thumbnail(&updated, || panic!()).unwrap().width(), 320);
            assert_eq!(manage(&root, Action::Inspect).unwrap().stats.count, 1);
            if mode == 0 {
                manage(&root, Action::Clear).unwrap();
                assert!(Path::new(&second).exists() && file.exists());
                thumbnail(&updated, || image::open(&second).ok());
                db.delete_rows(&[updated]).unwrap();
            } else if mode == 1 {
                db.delete_folder_by_prefix("child").unwrap();
            } else {
                fs::remove_file(file).unwrap();
                scan_vault(&root, &db).unwrap();
            }
            assert!(!Path::new(&second).exists());
            assert_eq!(manage(&root, Action::Inspect).unwrap().stats.count, 0);
        }
    }
}
