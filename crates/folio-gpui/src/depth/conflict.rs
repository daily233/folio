use super::ConflictPolicy;
use anyhow::{Context, Result, ensure};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
};

pub(crate) struct Conflict {
    pub name: String,
    pub preview: String,
    pub protected: bool,
    pub reply: Sender<ConflictPolicy>,
}

pub(super) fn protect(path: &Path, sources: &[&str]) -> Result<()> {
    if path.try_exists()? {
        let dest = path.canonicalize()?;
        for source in sources {
            ensure!(
                Path::new(source).canonicalize()? != dest
                    && !same_file::is_same_file(source, &dest)?,
                "禁止覆盖源素材"
            );
        }
    }
    Ok(())
}

pub(super) fn numbered(path: &Path, n: u64) -> Result<PathBuf> {
    let mut name = path.file_stem().context("文件名无效")?.to_owned();
    name.push(format!("_{n}"));
    if let Some(ext) = path.extension() {
        name.push(".");
        name.push(ext);
    }
    Ok(path.with_file_name(name))
}

pub(crate) trait Prompt {
    fn present(&self, conflict: Conflict) -> Result<()>;
}
impl Prompt for Sender<crate::Completion> {
    fn present(&self, conflict: Conflict) -> Result<()> {
        self.send(Box::new(move |s, _| s.board.conflicts.push_back(conflict)))
            .map_err(|_| anyhow::anyhow!("已取消"))
    }
}
fn ask(done: &impl Prompt, path: &Path, next: &Path, sources: &[&str]) -> Result<ConflictPolicy> {
    let (reply, rx) = mpsc::channel();
    let name = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let conflict = Conflict {
        name: name(path),
        preview: name(next),
        protected: protect(path, sources).is_err(),
        reply,
    };
    done.present(conflict)?;
    rx.recv().map_err(|_| anyhow::anyhow!("已取消"))
}

pub(crate) fn destination(
    done: &impl Prompt,
    path: &Path,
    sources: &[&str],
) -> Result<(PathBuf, ConflictPolicy)> {
    if path.try_exists()? {
        for n in 1.. {
            let next = numbered(path, n)?;
            if !next.try_exists()? {
                let policy = ask(done, path, &next, sources)?;
                return Ok((
                    if policy == ConflictPolicy::Increment {
                        next
                    } else {
                        path.into()
                    },
                    policy,
                ));
            }
        }
    }
    Ok((path.into(), ConflictPolicy::Increment))
}

// Choose a single prefix for the entire sequence, including sparse prior exports.
pub(super) fn sequence(
    done: &impl Prompt,
    dir: &Path,
    stem: &str,
    sources: &[&str],
) -> Result<(String, ConflictPolicy)> {
    let mut frames = std::collections::BTreeMap::<String, Vec<PathBuf>>::new();
    let key_for = |name: &str| {
        if cfg!(windows) {
            name.to_lowercase()
        } else {
            name.to_owned()
        }
    };
    let key = key_for(stem);
    for entry in dir.read_dir()? {
        let path = entry?.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let name = key_for(name);
        if let Some((prefix, index)) = name.strip_suffix(".png").and_then(|s| s.rsplit_once('_'))
            && prefix.starts_with(&key)
            && let Ok(frame) = index.parse::<u64>()
            && frame > 0
            && index == format!("{frame:06}")
        {
            frames.entry(prefix.into()).or_default().push(path);
        }
    }
    if let Some(mut existing) = frames.remove(&key) {
        existing.sort();
        let conflict = existing
            .iter()
            .find(|p| protect(p, sources).is_err())
            .unwrap_or(&existing[0]);
        for n in 1.. {
            let next = format!("{stem}_{n}");
            if !frames.contains_key(&key_for(&next)) {
                let preview = dir.join(format!("{next}_000001.png"));
                let policy = ask(done, conflict, &preview, sources)?;
                return Ok((
                    if policy == ConflictPolicy::Increment {
                        next
                    } else {
                        stem.into()
                    },
                    policy,
                ));
            }
        }
    }
    Ok((stem.into(), ConflictPolicy::Increment))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ConflictPolicy::*;
    use std::fs;
    struct Choice(&'static str, Option<ConflictPolicy>, bool);
    impl Prompt for Choice {
        fn present(&self, c: Conflict) -> Result<()> {
            assert_eq!(c.preview, self.0);
            assert_eq!(c.protected, self.2);
            if let Some(policy) = self.1 {
                c.reply.send(policy).unwrap();
            }
            Ok(())
        }
    }
    #[test]
    fn prompt_only_for_conflicts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("foo.png");
        let img = image::RgbaImage::new(2, 2);
        let write = |choice: &Choice, sources: &[&str]| -> Result<()> {
            let (target, policy) = destination(choice, &path, sources)?;
            super::super::save(&img, &target, policy, sources)
        };
        write(&Choice("unexpected", None, false), &[])?;
        assert!(path.is_file());
        fs::write(&path, b"old")?;
        assert!(write(&Choice("foo_1.png", None, false), &[]).is_err());
        write(&Choice("foo_1.png", Some(Increment), false), &[])?;
        assert!(dir.path().join("foo_1.png").is_file());
        assert_eq!(fs::read(&path)?, b"old");
        assert!(
            write(
                &Choice("foo_2.png", Some(Overwrite), true),
                &[path.to_str().unwrap()]
            )
            .is_err()
        );
        assert_eq!(fs::read(&path)?, b"old");
        write(&Choice("foo_2.png", Some(Overwrite), false), &[])?;
        assert_eq!(image::open(path)?.into_rgba8(), img);
        Ok(())
    }
    #[test]
    fn sparse_sequence_uses_one_available_prefix() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let pick = |choice: &Choice| sequence(choice, dir.path(), "a_depth", &[]);
        assert_eq!(pick(&Choice("unexpected", None, false))?.0, "a_depth");
        for name in ["a_depth_000003.png", "a_depth_1_000002.png"] {
            fs::write(dir.path().join(name), b"old")?;
        }
        assert_eq!(
            pick(&Choice("a_depth_2_000001.png", Some(Increment), false))?.0,
            "a_depth_2"
        );
        Ok(())
    }
}
