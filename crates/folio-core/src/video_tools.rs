//! Shared binary discovery for the metadata scanner and desktop media workers.
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

pub fn managed_dir() -> Option<PathBuf> {
    crate::thumbnails::cache_directory()
        .map(|d| {
            if d.ends_with("thumbnails") {
                d.parent().unwrap_or(&d).join("ffmpeg")
            } else {
                d.join("ffmpeg")
            }
        })
        .or_else(|| {
            env::var_os("APPDATA").map(|d| PathBuf::from(d).join("com.daily233.folio/cache/ffmpeg"))
        })
}

fn locate(
    name: &str,
    managed: Option<PathBuf>,
    adjacent: Option<PathBuf>,
    paths: impl IntoIterator<Item = PathBuf>,
) -> Option<PathBuf> {
    let file = format!("{name}{}", env::consts::EXE_SUFFIX);
    managed
        .into_iter()
        .chain(adjacent)
        .chain(paths)
        .filter(|d| d.is_absolute())
        .map(|dir| dir.join(&file))
        .find(|p| p.is_file())
}
fn find(name: &str) -> Option<PathBuf> {
    let adjacent = env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_owned));
    let mut dirs: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default()).collect();
    #[cfg(windows)]
    {
        dirs.extend([
            PathBuf::from("C:/ffmpeg/bin"),
            PathBuf::from("C:/Program Files/ffmpeg/bin"),
        ]);
        for (key, child) in [
            ("LOCALAPPDATA", "Microsoft/WinGet/Links"),
            ("USERPROFILE", "scoop/shims"),
        ] {
            if let Some(d) = env::var_os(key) {
                dirs.push(PathBuf::from(d).join(child));
            }
        }
    }
    #[cfg(not(windows))]
    dirs.extend([
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/opt/homebrew/bin"),
    ]);
    locate(name, managed_dir(), adjacent, dirs)
}
pub fn find_ffmpeg() -> Option<PathBuf> {
    find("ffmpeg")
}
pub fn find_ffprobe() -> Option<PathBuf> {
    find("ffprobe")
}
pub fn command(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    cmd.stdin(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn managed_precedes_adjacent_and_path() {
        let temp = tempfile::tempdir().unwrap();
        let dirs = ["managed", "adjacent", "path"].map(|d| temp.path().join(d));
        for dir in &dirs {
            std::fs::create_dir(dir).unwrap();
        }
        for name in ["ffmpeg", "ffprobe"] {
            let paths = dirs
                .clone()
                .map(|d| d.join(format!("{name}{}", env::consts::EXE_SUFFIX)));
            for p in paths.iter().rev() {
                std::fs::write(p, b"fixture").unwrap();
                assert_eq!(
                    locate(
                        name,
                        Some(dirs[0].clone()),
                        Some(dirs[1].clone()),
                        [dirs[2].clone()]
                    )
                    .as_ref(),
                    Some(p)
                );
            }
        }
    }
    #[test]
    fn mov_classification() {
        for ext in ["MOV", "mov", "Mov"] {
            assert_eq!(
                crate::scanner::classify_extension(ext),
                ("video", "MOV".into())
            );
        }
    }
}
