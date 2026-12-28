use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum LocalDeleteMode {
    #[default]
    Trash,
    Permanent,
}

pub fn delete_all(paths: &[PathBuf], mode: LocalDeleteMode) -> Result<(), String> {
    delete_with_progress(paths, mode, |_| {})
}

pub fn delete_with_progress(
    paths: &[PathBuf],
    mode: LocalDeleteMode,
    report: impl Fn(usize) + Sync,
) -> Result<(), String> {
    use std::{
        sync::Mutex,
        time::{Duration, Instant},
    };
    let progress = Mutex::new((0usize, Instant::now()));
    if paths.is_empty() {
        return Ok(());
    }
    match mode {
        LocalDeleteMode::Trash => trash::delete_all(paths).map_err(|e| e.to_string()),
        LocalDeleteMode::Permanent => crate::pool()?
            .install(|| {
                paths.par_iter().try_for_each(|p| {
                    if p.is_dir() && !p.is_symlink() {
                        fs::remove_dir_all(p)
                    } else {
                        fs::remove_file(p)
                    }?;
                    let mut current = progress.lock().unwrap();
                    current.0 += 1;
                    if current.0 < paths.len() && current.1.elapsed() >= Duration::from_millis(75) {
                        report(current.0);
                        current.1 = Instant::now();
                    }
                    Ok::<_, std::io::Error>(())
                })
            })
            .map_err(|e| e.to_string()),
    }
}
