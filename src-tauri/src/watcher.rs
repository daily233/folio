use tauri::{AppHandle, Emitter};
pub struct VaultWatcher(folio_core::watcher::VaultWatcher);
impl VaultWatcher {
    pub fn start(root: std::path::PathBuf, app: AppHandle) -> Result<Self, String> {
        folio_core::watcher::VaultWatcher::start(root, move |_| {
            let _ = app.emit("folio://fs-changed", ());
        })
        .map(Self)
    }
    pub fn pause(&self) -> folio_core::watcher::WatcherPauseGuard {
        self.0.pause()
    }
}
