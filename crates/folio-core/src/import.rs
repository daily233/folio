use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ImportMode {
    #[default]
    Copy,
    Move,
}

#[derive(Clone, Serialize)]
pub struct ImportProgress {
    pub done: usize,
    pub total: usize,
    pub current_name: String,
    pub phase: &'static str,
}
#[derive(Default)]
pub struct Imported {
    pub paths: HashSet<String>,
    pub files: usize,
}

pub fn unique_dest_path(dir: &Path, name: &str, reserved: &mut HashSet<String>) -> PathBuf {
    let p = Path::new(name);
    let base = p.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    for i in 0usize.. {
        let candidate = if i == 0 {
            dir.join(name)
        } else {
            dir.join(format!("{base} ({i}){ext}"))
        };
        if fs::symlink_metadata(&candidate).is_err()
            && reserved.insert(candidate.to_string_lossy().to_lowercase())
        {
            return candidate;
        }
    }
    unreachable!()
}

fn transfer(src: &Path, dst: &Path, mode: ImportMode) -> io::Result<()> {
    let metadata = fs::symlink_metadata(src)?;
    if !metadata.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    if mode == ImportMode::Move {
        if fs::symlink_metadata(dst).is_ok() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        match fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(e)
                if e.kind() == io::ErrorKind::CrossesDevices
                    || (cfg!(windows) && e.raw_os_error() == Some(17)) => {}
            Err(e) => return Err(e),
        }
    }
    let mut input = fs::File::open(src)?;
    let mut out = fs::File::create_new(dst)?;
    let result = io::copy(&mut input, &mut out).and_then(|bytes| {
        if bytes != metadata.len() {
            Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "source size changed during transfer",
            ))
        } else {
            Ok(())
        }
    });
    drop(out);
    drop(input);
    if let Err(e) = result {
        let _ = fs::remove_file(dst);
        return Err(e);
    }
    if mode == ImportMode::Move {
        fs::remove_file(src)?;
    }
    Ok(())
}

pub fn transfer_all(
    jobs: &[(PathBuf, PathBuf)],
    mode: ImportMode,
    report: impl Fn(ImportProgress) + Sync,
) -> Result<(), String> {
    let total = jobs.len();
    let state = Mutex::new((0, Instant::now()));
    let phase = "import";
    report(ImportProgress {
        done: 0,
        total,
        current_name: String::new(),
        phase,
    });
    crate::pool()?.install(|| {
        jobs.par_iter().try_for_each(|(src, dst)| {
            transfer(src, dst, mode).map_err(|e| format!("{}: {e}", src.display()))?;
            let mut s = state.lock().unwrap();
            s.0 += 1;
            if s.0 == total || s.1.elapsed() >= Duration::from_millis(75) {
                report(ImportProgress {
                    done: s.0,
                    total,
                    current_name: dst
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    phase,
                });
                s.1 = Instant::now();
            }
            Ok(())
        })
    })
}

pub(crate) fn visible(e: &walkdir::DirEntry) -> bool {
    let name = e.file_name().to_string_lossy();
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Windows hidden and reparse-point attributes, including junctions.
        if e.metadata()
            .is_ok_and(|m| m.file_attributes() & (0x2 | 0x400) != 0)
        {
            return false;
        }
    }
    !name.starts_with('.') && !name.eq_ignore_ascii_case("Thumbs.db") && !e.path_is_symlink()
}

pub fn import_tree(
    root: &Path,
    target: &Path,
    paths: Vec<String>,
    cache: Option<&Path>,
    mode: ImportMode,
    report: impl Fn(ImportProgress) + Sync,
) -> Result<Imported, String> {
    let canonical = |p: &Path| dunce::canonicalize(p).map_err(|e| e.to_string());
    let root = canonical(root)?;
    let target = canonical(target)?;
    if !target.starts_with(&root) || target.starts_with(root.join(".folio")) {
        return Err("目标目录不在库内".into());
    }
    let mut reserved = HashSet::new();
    let mut seen = HashSet::new();
    let mut dirs = vec![];
    let mut jobs = vec![];
    let mut result = Imported::default();
    for path in paths {
        if Path::new(&path).is_symlink() {
            continue;
        }
        let src = canonical(Path::new(&path))?;
        if src.starts_with(&root) || root.starts_with(&src) {
            continue;
        }
        let Some(name) = src.file_name() else {
            continue;
        };
        let dest = unique_dest_path(&target, &name.to_string_lossy(), &mut reserved);
        for entry in walkdir::WalkDir::new(&src)
            .into_iter()
            .filter_entry(|e| visible(e) && !cache.is_some_and(|c| e.path().starts_with(c)))
        {
            let entry = entry.map_err(|e| e.to_string())?;
            let from = entry.path();
            if mode == ImportMode::Move && !seen.insert(from.to_owned()) {
                continue;
            }
            let dst = if entry.depth() == 0 {
                dest.clone()
            } else {
                dest.join(from.strip_prefix(&src).unwrap())
            };
            if entry.file_type().is_dir() {
                dirs.push((from.to_owned(), dst.clone()))
            } else if entry.file_type().is_file() {
                jobs.push((from.to_owned(), dst.clone()))
            } else {
                continue;
            }
            result.paths.insert(crate::scanner::normalize_rel_path(
                dst.strip_prefix(&root).unwrap(),
            ));
        }
    }
    for (_, dst) in &dirs {
        fs::create_dir(dst).map_err(|e| e.to_string())?
    }
    transfer_all(&jobs, mode, report)?;
    if mode == ImportMode::Move {
        for (from, _) in dirs.iter().rev() {
            let _ = fs::remove_dir(from);
        }
    }
    result.files = jobs.len();
    Ok(result)
}

/// Move one original within the vault. Keep the asset ID and compensate for SQL failures.
pub fn relocate(
    root: &std::path::Path,
    db: &crate::db::VaultDb,
    id: String,
    name: Option<String>,
    folder: Option<String>,
) -> Result<(), String> {
    fn validate_relative(s: &str) -> Result<(), String> {
        if std::path::Path::new(s).components().all(|c|matches!(c,std::path::Component::Normal(n) if !n.to_string_lossy().starts_with('.'))){Ok(())}else{Err("路径无效".into())}
    }
    let asset = db.get_asset(&id)?.ok_or("文件已移除")?;
    let from = root.join(&asset.relative_path);
    validate_relative(&asset.relative_path)?;
    if from.is_symlink()
        || !from.is_file()
        || !from
            .canonicalize()
            .map_err(|e| e.to_string())?
            .starts_with(root.canonicalize().map_err(|e| e.to_string())?)
    {
        return Err("文件已变更".into());
    }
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
    if name.is_empty() || name.contains(['/', '\\', ':']) || name.ends_with([' ', '.']) {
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
        if let Err(e) = db.update_asset_location(&id, &folder, &relative, &to.to_string_lossy()) {
            fs::rename(to, from).map_err(|e| e.to_string())?;
            return Err(e);
        }
    }
    Ok(())
}
