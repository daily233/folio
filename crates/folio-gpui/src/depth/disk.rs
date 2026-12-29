// Optional, bounded preview cache. Keep f32 bits so re-opening a board cannot
// move a very narrow Near/Far threshold. Exports never populate it per frame.
use super::{DepthField, Purge, cache};
use anyhow::{Result, ensure};
use folio_core::models::Asset;
use ring::digest::{SHA256, digest};
use std::{collections::HashSet, sync::Mutex};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

// Serialize publishing and purging without holding the UI's in-memory locks.
static IO: Mutex<()> = Mutex::new(());
fn hash(s: &str) -> String {
    digest(&SHA256, s.as_bytes())
        .as_ref()
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect()
}
fn path(dir: &Path, a: &Asset, key: &str) -> PathBuf {
    dir.join(format!(
        "{}_{}_{}.f32",
        hash(&a.id),
        hash(&a.abs_path),
        hash(key)
    ))
}
fn parts(path: &Path) -> Option<Vec<&str>> {
    let fields = path
        .file_name()?
        .to_str()?
        .strip_suffix(".f32")?
        .split('_')
        .collect::<Vec<_>>();
    (matches!(fields.len(), 1 | 3)
        && fields
            .iter()
            .all(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())))
    .then_some(fields)
}
pub(super) fn purge(dir: &Path, p: &Purge) -> Result<()> {
    let ids = p.ids.iter().map(|s| hash(s)).collect::<HashSet<_>>();
    let paths = p.paths.iter().map(|s| hash(s)).collect::<HashSet<_>>();
    let _lock = IO.lock().unwrap();
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)?.flatten() {
        let file = entry.path();
        if let Some(names) = parts(&file)
            && (p.all || names.len() == 3 && (ids.contains(names[0]) || paths.contains(names[1])))
        {
            let _ = fs::remove_file(file);
        }
    }
    Ok(())
}
pub(super) fn read(dir: &Path, a: &Asset, key: &str, generation: u64) -> Result<DepthField> {
    let _lock = IO.lock().unwrap();
    ensure!(cache::generation() == generation);
    let p = path(dir, a, key);
    if !p.exists() {
        // Old keys are one-way hashes. Claim only an exact match.
        let legacy = dir.join(format!("{}.f32", hash(key)));
        if legacy.is_file() {
            fs::rename(legacy, &p)?;
        }
    }
    ensure!(fs::metadata(&p)?.len() <= 16 * 1024 * 1024);
    let data = fs::read(p)?;
    ensure!(data.len() >= 40);
    let (hash, bytes) = data.split_at(32);
    ensure!(digest(&SHA256, bytes).as_ref() == hash);
    let width = u32::from_le_bytes(bytes[0..4].try_into()?);
    let height = u32::from_le_bytes(bytes[4..8].try_into()?);
    ensure!(
        width > 0
            && height > 0
            && width as u64 * height as u64 == (bytes.len() - 8) as u64 / 4
            && (bytes.len() - 8) % 4 == 0
    );
    let values = bytes[8..]
        .chunks_exact(4)
        .map(|v| f32::from_le_bytes(v.try_into().unwrap()))
        .collect();
    Ok(DepthField {
        width,
        height,
        values,
    })
}
pub(super) fn write(
    dir: &Path,
    a: &Asset,
    key: &str,
    field: &DepthField,
    generation: u64,
) -> Result<()> {
    fs::create_dir_all(dir)?;
    let mut bytes = Vec::with_capacity(field.values.len() * 4 + 8);
    bytes.extend(field.width.to_le_bytes());
    bytes.extend(field.height.to_le_bytes());
    for v in &field.values {
        bytes.extend(v.to_le_bytes());
    }
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(digest(&SHA256, &bytes).as_ref())?;
    file.write_all(&bytes)?;
    let _lock = IO.lock().unwrap();
    ensure!(cache::generation() == generation);
    file.persist(path(dir, a, key))?;
    let mut maps = fs::read_dir(dir)?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            parts(&p)?;
            Some((e.metadata().ok()?.modified().ok()?, p))
        })
        .collect::<Vec<_>>();
    maps.sort_unstable();
    for (_, p) in maps.into_iter().rev().skip(128) {
        let _ = fs::remove_file(p);
    }
    Ok(())
}
#[test]
fn offline_integrity() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let f = DepthField {
        width: 2,
        height: 1,
        values: vec![0.125, 0.81],
    };
    let a = crate::media::local_record(
        Path::new("photo.png"),
        "photo.png".into(),
        "image",
        "PNG".into(),
        0,
    );
    let epoch = cache::generation();
    write(dir, &a, "abc", &f, epoch).unwrap();
    let legacy = dir.join(format!("{}.f32", hash("abc")));
    fs::rename(path(dir, &a, "abc"), &legacy).unwrap();
    assert_eq!(read(dir, &a, "abc", epoch).unwrap().values, f.values);
    assert!(!legacy.exists());
    assert!(read(dir, &a, "other", epoch).is_err());
    fs::write(path(dir, &a, "abc"), [0; 48]).unwrap();
    assert!(read(dir, &a, "abc", epoch).is_err());
}
