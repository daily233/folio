// Optional, bounded preview cache. Keep f32 bits so re-opening a board cannot
// move a very narrow Near/Far threshold. Exports never populate it per frame.
use super::DepthField;
use anyhow::{Result, ensure};
use ring::digest::{SHA256, digest};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

fn path(dir: &Path, key: &str) -> PathBuf {
    let id: String = digest(&SHA256, key.as_bytes())
        .as_ref()
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect();
    dir.join(format!("{id}.f32"))
}
pub(super) fn read(dir: &Path, key: &str) -> Result<DepthField> {
    let p = path(dir, key);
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
pub(super) fn write(dir: &Path, key: &str, field: &DepthField) -> Result<()> {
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
    file.persist(path(dir, key))?;
    let mut maps = fs::read_dir(dir)?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            let name = p.file_stem()?.to_str()?;
            if !p.ends_with(format!("{name}.f32"))
                || name.len() != 64
                || !name.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return None;
            }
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
    write(dir, "abc", &f).unwrap();
    assert_eq!(read(dir, "abc").unwrap().values, f.values);
    assert!(read(dir, "other").is_err());
    fs::write(path(dir, "abc"), [0; 48]).unwrap();
    assert!(read(dir, "abc").is_err());
}
