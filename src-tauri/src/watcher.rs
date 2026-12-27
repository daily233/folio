use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub struct VaultWatcher {
    _watcher: RecommendedWatcher,
}

impl VaultWatcher {
    pub fn start(root: PathBuf, app: AppHandle) -> Result<Self, String> {
        let (tx, rx) = channel::<notify::Result<Event>>();
        let mut watcher = RecommendedWatcher::new(
            move |res| {
                let _ = tx.send(res);
            },
            Config::default(),
        )
        .map_err(|e| format!("watcher init: {e}"))?;

        watcher
            .watch(&root, RecursiveMode::Recursive)
            .map_err(|e| format!("watch root: {e}"))?;

        std::thread::spawn(move || {
            let mut last_emit = Instant::now() - Duration::from_secs(5);
            while let Ok(res) = rx.recv() {
                if let Ok(event) = res {
                    let is_internal = event.paths.iter().all(|p| {
                        p.components().any(|c| c.as_os_str() == ".folio")
                    });
                    if is_internal {
                        continue;
                    }
                    if last_emit.elapsed() >= Duration::from_millis(600) {
                        last_emit = Instant::now();
                        let _ = app.emit("folio://fs-changed", ());
                    }
                }
            }
        });

        Ok(Self { _watcher: watcher })
    }
}
