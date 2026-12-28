use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::PathBuf;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

#[derive(Default, Clone)]
struct Pause(Arc<AtomicUsize>);

pub struct WatcherPauseGuard(Pause);

impl Pause {
    fn guard(&self) -> WatcherPauseGuard {
        self.0.fetch_add(1, Ordering::AcqRel);
        WatcherPauseGuard(self.clone())
    }
    fn active(&self) -> bool {
        self.0.load(Ordering::Acquire) > 0
    }
}

impl Drop for WatcherPauseGuard {
    fn drop(&mut self) {
        let pause = self.0.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            pause.0.fetch_sub(1, Ordering::AcqRel);
        });
    }
}

pub struct VaultWatcher {
    pause: Pause,
    _watcher: RecommendedWatcher,
}

impl VaultWatcher {
    pub fn pause(&self) -> WatcherPauseGuard {
        self.pause.guard()
    }
    pub fn start(root: PathBuf, app: AppHandle) -> Result<Self, String> {
        let pause = Pause::default();
        let sender = pause.clone();
        let receiver = pause.clone();
        let (tx, rx) = channel::<notify::Result<Event>>();
        let mut watcher = RecommendedWatcher::new(
            move |res| {
                if !sender.active() {
                    let _ = tx.send(res);
                }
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
                    let is_internal = event
                        .paths
                        .iter()
                        .all(|p| p.components().any(|c| c.as_os_str() == ".folio"));
                    if is_internal || receiver.active() || event.kind.is_access() {
                        continue;
                    }
                    if last_emit.elapsed() >= Duration::from_millis(600) {
                        last_emit = Instant::now();
                        let _ = app.emit("folio://fs-changed", ());
                    }
                }
            }
        });

        Ok(Self {
            pause,
            _watcher: watcher,
        })
    }
}

#[test]
fn nested_pause() {
    let pause = Pause::default();
    let a = pause.guard();
    let b = pause.guard();
    assert_eq!(pause.0.load(Ordering::Acquire), 2);
    drop(a);
    drop(b);
    assert!(pause.active());
    for _ in 0..100 {
        if !pause.active() {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("pause never released")
}
