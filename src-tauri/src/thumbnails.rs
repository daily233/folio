//! Local-only derivatives. Publish under the runtime lock, never while decoding a large original.
use crate::{commands::VaultRuntime, models::Asset};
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

pub struct Cache {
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
    count: u64,
    size_bytes: u64,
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

pub fn remove_assets(cache: Option<&Cache>, covers: Option<&Path>, ids: &[&str]) -> io::Result<()> {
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
    let ext = if transparent && img.color().has_alpha() {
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

fn source(rt: &VaultRuntime, a: &Asset) -> Option<PathBuf> {
    let path = match a.file_type.as_str() {
        "image" => &a.abs_path,
        "video" => a.cover_path.as_ref().unwrap_or(&a.abs_path),
        _ => return None,
    };
    let p = dunce::canonicalize(path).ok()?;
    (p.is_file() && p.starts_with(dunce::canonicalize(&rt.root_path).ok()?)).then_some(p)
}

pub fn thumbnail(runtime: &crate::media_server::Runtime, id: &str) -> Option<PathBuf> {
    let (original, key, generation, alpha) = {
        let guard = runtime.lock().ok()?;
        let rt = guard.as_ref()?;
        let a = rt.db.get_asset(id).ok()??;
        let path = source(rt, &a)?;
        let auto = a.file_type == "video" && a.cover_path.is_none();
        let Some(cache) = rt
            .db
            .cache
            .as_ref()
            .filter(|c| c.enabled() && a.format != "SVG")
        else {
            return (!auto).then_some(path);
        };
        let key = fingerprint(&a, &path).ok()?;
        if let Some(hit) = cache.hit(&key) {
            return Some(hit);
        }
        if auto {
            return None;
        }
        (
            path,
            key,
            cache.generation,
            a.file_type == "image" && matches!(a.format.as_str(), "PNG" | "WEBP" | "GIF"),
        )
    };
    let small = image::open(&original)
        .ok()
        .and_then(|img| encode(img, alpha).ok());
    let guard = runtime.lock().ok()?;
    let rt = guard.as_ref()?;
    let a = rt.db.get_asset(id).ok()??;
    if source(rt, &a)? != original || fingerprint(&a, &original).ok()? != key {
        return None;
    }
    let cache = rt.db.cache.as_ref()?;
    if cache.generation != generation {
        return Some(original);
    }
    cache
        .hit(&key)
        .or_else(|| cache.write(id, &key, &small?).ok())
        .or(Some(original))
}

pub fn save_frame(rt: &VaultRuntime, id: &str, data: &str) -> Result<bool, String> {
    use base64::Engine;
    let a = rt.db.get_asset(id)?.ok_or("资产已删除")?;
    if a.file_type != "video" || a.cover_path.is_some() {
        return Ok(false);
    }
    let Some(cache) = rt.db.cache.as_ref().filter(|c| c.enabled()) else {
        return Ok(false);
    };
    let path = source(rt, &a).ok_or("视频不可用")?;
    let key = fingerprint(&a, &path).map_err(|e| e.to_string())?;
    if cache.hit(&key).is_some() {
        return Ok(true);
    }
    let raw = data
        .strip_prefix("data:image/jpeg;base64,")
        .filter(|s| s.len() < 2_000_000)
        .ok_or("缩略图格式错误")?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw)
        .map_err(|e| e.to_string())?;
    let (w, h) = image::ImageReader::with_format(Cursor::new(&bytes), ImageFormat::Jpeg)
        .into_dimensions()
        .map_err(|e| e.to_string())?;
    if w.max(h) > EDGE {
        return Err("缩略图过大".into());
    }
    cache
        .write(id, &key, &Small { ext: "jpg", bytes })
        .map_err(|e| e.to_string())?;
    Ok(true)
}

pub fn save_cover(rt: &VaultRuntime, id: &str, bytes: &[u8]) -> Result<(), String> {
    let mut a = rt.db.get_asset(id)?.ok_or("资产已删除")?;
    if a.file_type != "video" || uuid::Uuid::parse_str(id).is_err() {
        return Err("视频 ID 无效".into());
    }
    let small = encode(
        image::load_from_memory_with_format(bytes, ImageFormat::Png).map_err(|e| e.to_string())?,
        false,
    )?;
    let dir = rt.root_path.join(".folio/covers");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if !dunce::canonicalize(&dir)
        .map_err(|e| e.to_string())?
        .starts_with(dunce::canonicalize(&rt.root_path).map_err(|e| e.to_string())?)
    {
        return Err("封面目录无效".into());
    }
    let path = dir.join(format!("{id}.{}.png", uuid::Uuid::new_v4()));
    fs::write(&path, bytes).map_err(|e| e.to_string())?;
    let previous = a.cover_path.replace(path.to_string_lossy().into_owned());
    let result = (|| {
        if let Some(cache) = rt.db.cache.as_ref().filter(|c| c.enabled()) {
            let key = fingerprint(&a, &path).map_err(|e| e.to_string())?;
            cache.write(id, &key, &small).map_err(|e| e.to_string())?;
        } else {
            remove_assets(rt.db.cache.as_ref(), None, &[id]).map_err(|e| e.to_string())?
        }
        rt.db.set_asset_cover(id, &path.to_string_lossy())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&path);
    } else if let Some(old) = previous.map(PathBuf::from).filter(|p| {
        p.parent() == Some(&dir)
            && p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with(&format!("{id}.")))
    }) {
        let _ = fs::remove_file(old);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::VaultDb, scanner::scan_vault};
    use base64::Engine;

    fn setup(name: &str) -> (tempfile::TempDir, VaultRuntime, Asset) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        let mut db = VaultDb::open(&root.join(".folio/folio.db")).unwrap();
        db.cache = Cache::load(
            &tmp.path().join("install"),
            &tmp.path().join("settings/app_config.json"),
            &root,
        );
        let file = root.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        if name.ends_with("mp4") {
            fs::write(&file, b"video").unwrap()
        } else {
            DynamicImage::new_rgb8(960, 540).save(&file).unwrap();
        }
        scan_vault(&root, &db).unwrap();
        let asset = db.list_assets().unwrap().pop().unwrap();
        (
            tmp,
            VaultRuntime {
                root_path: root,
                db,
                _watcher: None,
            },
            asset,
        )
    }

    fn files(rt: &VaultRuntime) -> Vec<PathBuf> {
        fs::read_dir(rt.db.cache.as_ref().unwrap().dir())
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect()
    }

    #[test]
    fn config_fallback_keeps_vault_and_rejects_overlap() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("vault");
        fs::create_dir(&root).unwrap();
        let config = tmp.path().join("user/app_config.json");
        let blocked = tmp.path().join("blocked");
        fs::write(&blocked, b"not a directory").unwrap();
        let mut app = crate::storage::AppConfig::default();
        app.select(&config, &root).unwrap();
        let mut cache = Cache::load(&blocked, &config, &root).unwrap();
        assert_eq!(
            cache.dir(),
            dunce::canonicalize(config.parent().unwrap().join("cache").join("thumbnails")).unwrap()
        );
        assert!(cache.enabled());
        assert!(cache.change(&root, &root.join("cache"), true).is_err());
        assert!(!root.join("cache").exists());
        let other = tmp.path().join("custom");
        cache.change(&root, &other, false).unwrap();
        let mut app = crate::storage::AppConfig::load(&config);
        assert_eq!(app.vault_root.as_deref(), root.to_str());
        app.select(&config, &root).unwrap();
        let cache = Cache::load(&blocked, &config, &root).unwrap();
        assert_eq!(cache.dir(), dunce::canonicalize(&other).unwrap());
        assert!(!cache.enabled());
    }

    #[test]
    fn delete_assets_prune_and_folder_remove_all_derivatives() {
        for mode in ["delete", "prune", "folder"] {
            let (_tmp, rt, a) = setup("child/image.png");
            let dir = rt.db.cache.as_ref().unwrap().dir();
            let covers = rt.root_path.join(".folio/covers");
            fs::create_dir_all(&covers).unwrap();
            for suffix in ["_old.jpg", ".png", "_new.webp", "_stale.tmp", ".jpeg"] {
                fs::write(dir.join(format!("{}{suffix}", a.id)), b"small").unwrap();
            }
            for ext in ["jpg", "png"] {
                fs::write(covers.join(format!("{}.{ext}", a.id)), b"full").unwrap();
            }
            let other = dir.join(format!("{}_keep.jpg", uuid::Uuid::new_v4()));
            fs::write(&other, b"keep").unwrap();
            match mode {
                "delete" => {
                    use folio_core::delete::{delete_all, LocalDeleteMode};
                    delete_all(&[PathBuf::from(&a.abs_path)], LocalDeleteMode::Permanent).unwrap();
                    rt.db
                        .batch(|| rt.db.delete_rows(std::slice::from_ref(&a)))
                        .unwrap();
                }
                "prune" => {
                    fs::remove_file(&a.abs_path).unwrap();
                    scan_vault(&rt.root_path, &rt.db).unwrap();
                }
                _ => {
                    fs::remove_dir_all(rt.root_path.join("child")).unwrap();
                    rt.db.delete_folder_by_prefix("child").unwrap();
                }
            }
            assert!(rt.db.get_asset(&a.id).unwrap().is_none());
            assert!(!Path::new(&a.abs_path).exists());
            assert_eq!(files(&rt), [other]);
            assert_eq!(fs::read_dir(covers).unwrap().count(), 0);
        }
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut data = Cursor::new(Vec::new());
        DynamicImage::new_rgba8(w, h)
            .write_to(&mut data, ImageFormat::Png)
            .unwrap();
        data.into_inner()
    }

    #[test]
    fn save_video_cover_replaces_auto_and_rejects_late_frame() {
        let (_tmp, rt, a) = setup("video.mp4");
        let jpeg = encode(DynamicImage::new_rgb8(480, 270), false).unwrap();
        let data = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(jpeg.bytes)
        );
        assert!(save_frame(&rt, &a.id, &data).unwrap());
        let old = files(&rt).pop().unwrap();
        save_cover(&rt, &a.id, &png(720, 360)).unwrap();
        let first = rt.db.get_asset(&a.id).unwrap().unwrap().cover_path.unwrap();
        assert!(!old.exists());
        let first_thumb = files(&rt).pop().unwrap();
        assert_eq!(image::image_dimensions(&first_thumb).unwrap(), (480, 240));
        save_cover(&rt, &a.id, &png(600, 900)).unwrap();
        assert!(!Path::new(&first).exists());
        assert!(!first_thumb.exists());
        let second = rt.db.get_asset(&a.id).unwrap().unwrap().cover_path.unwrap();
        assert_ne!(first, second);
        assert!(!save_frame(&rt, &a.id, &data).unwrap());
        assert_eq!(files(&rt).len(), 1);
        assert_eq!(image::image_dimensions(&files(&rt)[0]).unwrap(), (320, 480));
        assert_eq!(image::image_dimensions(second).unwrap(), (600, 900));
    }

    #[test]
    fn clear_thumbnail_cache_preserves_original_cover_and_unrelated_files() {
        let (tmp, mut rt, a) = setup("video.mp4");
        assert!(tmp.path().join("install/cache.config.json").exists());
        save_cover(&rt, &a.id, &png(640, 320)).unwrap();
        let cover = rt.db.get_asset(&a.id).unwrap().unwrap().cover_path.unwrap();
        let cache = rt.db.cache.as_mut().unwrap();
        let keep = cache.dir().join(format!("{}.jpg", uuid::Uuid::new_v4()));
        fs::write(&keep, b"unrelated").unwrap();
        let stats = cache.stats().unwrap();
        assert_eq!(stats.count, 1);
        assert!(stats.size_bytes > 0);
        cache.clear().unwrap();
        let stats = cache.stats().unwrap();
        assert_eq!((stats.count, stats.size_bytes), (0, 0));
        assert!(keep.exists() && Path::new(&cover).exists() && Path::new(&a.abs_path).exists());
    }

    #[test]
    fn video_thumb_miss_hit_then_manual_refresh_and_rebuild() {
        use std::sync::{Arc, Mutex};
        let (_tmp, rt, a) = setup("video.mp4");
        let runtime = Arc::new(Mutex::new(Some(rt)));
        assert!(thumbnail(&runtime, &a.id).is_none());
        let frame = encode(DynamicImage::new_rgb8(480, 270), false).unwrap();
        let data = format!(
            "data:image/jpeg;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(frame.bytes)
        );
        {
            let guard = runtime.lock().unwrap();
            assert!(save_frame(guard.as_ref().unwrap(), &a.id, &data).unwrap());
        }
        let auto = thumbnail(&runtime, &a.id).unwrap();
        assert_eq!(image::image_dimensions(&auto).unwrap(), (480, 270));
        {
            let guard = runtime.lock().unwrap();
            save_cover(guard.as_ref().unwrap(), &a.id, &png(900, 600)).unwrap();
        }
        let manual = thumbnail(&runtime, &a.id).unwrap();
        assert!(!auto.exists());
        assert_eq!(image::image_dimensions(&manual).unwrap(), (480, 320));
        runtime
            .lock()
            .unwrap()
            .as_mut()
            .unwrap()
            .db
            .cache
            .as_mut()
            .unwrap()
            .clear()
            .unwrap();
        assert!(!manual.exists());
        assert_eq!(thumbnail(&runtime, &a.id).unwrap(), manual);
        assert!(manual.exists());
    }

    #[tokio::test]
    async fn thumb_http_first_read_hit_and_invalidation() {
        use std::sync::{Arc, Mutex};
        let (_tmp, rt, a) = setup("photo.png");
        let dir = rt.db.cache.as_ref().unwrap().dir().to_owned();
        let info = crate::media_server::start(Arc::new(Mutex::new(Some(rt)))).unwrap();
        let json = serde_json::to_value(info).unwrap();
        let url = format!(
            "{}/thumb/{}?token={}&v=1",
            json["baseUrl"].as_str().unwrap(),
            a.id,
            json["token"].as_str().unwrap()
        );
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        assert_eq!(
            client
                .get(url.replace("token=", "token=bad"))
                .send()
                .await
                .unwrap()
                .status(),
            403
        );
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        let first = client.get(&url).send().await.unwrap();
        assert_eq!(first.headers()["content-type"], "image/jpeg");
        let bytes = first.bytes().await.unwrap();
        let img = image::load_from_memory(&bytes).unwrap();
        assert_eq!((img.width(), img.height()), (480, 270));
        let file = fs::read_dir(&dir).unwrap().next().unwrap().unwrap().path();
        assert_eq!(fs::read(&file).unwrap(), bytes);
        let marker = encode(DynamicImage::new_rgb8(32, 32), false).unwrap().bytes;
        fs::write(&file, &marker).unwrap();
        assert_eq!(
            client
                .get(&url)
                .send()
                .await
                .unwrap()
                .bytes()
                .await
                .unwrap(),
            marker
        );
        fs::write(&a.abs_path, png(800, 400)).unwrap();
        let changed = client.get(&url).send().await.unwrap();
        assert_eq!(changed.headers()["content-type"], "image/png");
        let img = image::load_from_memory(&changed.bytes().await.unwrap()).unwrap();
        assert_eq!((img.width(), img.height()), (480, 240));
        assert!(img.color().has_alpha());
        assert!(!file.exists());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }
}

impl folio_core::db::Cleanup for Cache {
    fn remove(cache: Option<&Self>, covers: Option<&Path>, ids: &[&str]) -> io::Result<()> {
        remove_assets(cache, covers, ids)
    }
}
impl Clone for Cache {
    fn clone(&self) -> Self {
        Self {
            index: Default::default(),
            config: self.config.clone(),
            file: self.file.clone(),
            generation: self.generation,
        }
    }
}
