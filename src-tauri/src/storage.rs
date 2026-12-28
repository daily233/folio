use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    #[serde(rename = "cloudFirstIngest")]
    pub cloud_first_ingest: bool,
    #[serde(rename = "clipperToken")]
    pub clipper_token: String,
    #[serde(rename = "importMode")]
    pub import_mode: folio_core::import::ImportMode,
    #[serde(rename = "localDeleteMode")]
    pub local_delete_mode: folio_core::delete::LocalDeleteMode,
    pub vault_root: Option<String>,
    pub recent_vaults: Vec<String>,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}

impl AppConfig {
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|data| serde_json::from_slice(&data).ok())
            .unwrap_or_default()
    }
    pub fn remember(&mut self, root: &Path) {
        let name = root.to_string_lossy().into_owned();
        self.recent_vaults.retain(|p| p != &name);
        self.recent_vaults.insert(0, name.clone());
        self.recent_vaults.truncate(8);
        self.vault_root = Some(name);
    }
    pub fn select(&mut self, path: &Path, root: &Path) -> io::Result<()> {
        self.remember(root);
        let dir = path.parent().unwrap();
        fs::create_dir_all(dir)?;
        let temp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&temp, self)?;
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        Ok(())
    }
}

pub fn target(old: &Path, input: &str, migrate: bool) -> Result<PathBuf, String> {
    let path = Path::new(input.trim());
    if !path.is_absolute() {
        return Err("请输入完整目录路径".into());
    }
    let old = dunce::canonicalize(old).map_err(|e| e.to_string())?;
    let check = |p: &Path| {
        if p == old {
            return Err("已在当前目录".to_string());
        }
        if migrate && p.starts_with(&old) {
            return Err("无法迁移到当前库的子目录".into());
        }
        Ok(())
    };
    if let Some(parent) = path.ancestors().find(|p| p.exists()) {
        let resolved = dunce::canonicalize(parent).map_err(|e| e.to_string())?;
        check(&resolved.join(path.strip_prefix(parent).unwrap()))?;
    }
    fs::create_dir_all(path).map_err(|e| e.to_string())?;
    let dest = dunce::canonicalize(path).map_err(|e| e.to_string())?;
    check(&dest)?;
    if migrate
        && fs::read_dir(&dest)
            .map_err(|e| e.to_string())?
            .next()
            .is_some()
    {
        return Err("迁移请选择空目录".into());
    }
    Ok(dest)
}

pub fn copy_tree(old: &Path, new: &Path) -> io::Result<()> {
    for item in walkdir::WalkDir::new(old).min_depth(1) {
        let entry = item?;
        let path = entry.path();
        let dest = new.join(path.strip_prefix(old).unwrap());
        if entry.file_type().is_dir() {
            if dunce::canonicalize(path)? == new {
                return Err(io::Error::other("目录递归"));
            }
            fs::create_dir(dest)?;
        } else if entry.file_type().is_file() {
            let mut out = fs::File::create_new(dest)?;
            io::copy(&mut fs::File::open(path)?, &mut out)?;
        } else {
            return Err(io::Error::other(format!(
                "不支持迁移链接或特殊文件 {}",
                path.display()
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{db::VaultDb, scanner::scan_vault};
    #[test]
    fn config_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("app_config.json");
        let mut cfg = AppConfig::default();
        for i in (0..10).chain([5]) {
            cfg.select(&path, Path::new(&i.to_string())).unwrap()
        }
        let saved = AppConfig::load(&path);
        assert_eq!(saved.vault_root.as_deref(), Some("5"));
        assert_eq!(
            saved.recent_vaults,
            ["5", "9", "8", "7", "6", "4", "3", "2"]
        );
    }
    #[test]
    fn migration() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("old");
        fs::create_dir_all(old.join("a/b")).unwrap();
        fs::write(old.join("a/b/test.txt"), "test").unwrap();
        assert!(target(&old, old.to_str().unwrap(), false).is_err());
        assert!(target(&old, old.join("sub").to_str().unwrap(), true).is_err());
        let new = target(&old, tmp.path().join("new").to_str().unwrap(), true).unwrap();
        let dbpath = ".folio/folio.db";
        let db = VaultDb::open(&old.join(dbpath)).unwrap();
        scan_vault(&old, &db).unwrap();
        let id = db.list_assets().unwrap()[0].id.clone();
        let cover = ".folio/covers/frame.png";
        fs::create_dir_all(old.join(".folio/covers")).unwrap();
        fs::write(old.join(cover), "frame").unwrap();
        db.set_asset_cover(&id, old.join(cover).to_str().unwrap())
            .unwrap();
        drop(db);
        copy_tree(&old, &new).unwrap();
        let db = VaultDb::open(&new.join(dbpath)).unwrap();
        db.remap_paths(&old, &new).unwrap();
        scan_vault(&new, &db).unwrap();
        let asset = &db.list_assets().unwrap()[0];
        assert_eq!(id, asset.id);
        assert_eq!(Path::new(&asset.abs_path), new.join("a/b/test.txt"));
        assert_eq!(
            Path::new(asset.cover_path.as_ref().unwrap()),
            new.join(cover)
        );
        assert!(new.join(cover).exists());
    }
}

#[test]
fn legacy_defaults() {
    let config: AppConfig = serde_json::from_str(r#"{"recent_vaults":["old"]}"#).unwrap();
    let json = serde_json::json!(config);
    assert_eq!(json["cloudFirstIngest"], false);
    assert_eq!(json["importMode"], "copy");
    assert_eq!(json["localDeleteMode"], "trash");
}

#[test]
fn modes_roundtrip_preserves_cache() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("app_config.json");
    fs::write(&path, r#"{"thumbnailCacheDir":"existing"}"#).unwrap();
    let mut cfg = AppConfig::load(&path);
    cfg.import_mode = folio_core::import::ImportMode::Move;
    cfg.local_delete_mode = folio_core::delete::LocalDeleteMode::Permanent;
    cfg.select(&path, tmp.path()).unwrap();
    let reloaded = AppConfig::load(&path);
    assert_eq!(reloaded.import_mode, cfg.import_mode);
    assert_eq!(reloaded.local_delete_mode, cfg.local_delete_mode);
    assert_eq!(reloaded.extra["thumbnailCacheDir"], "existing");
}
