pub use folio_core::drive::{builtin, Authorization, DriveClient, MemoryDrive};
impl folio_core::drive::TokenStore for crate::commands::AppState {
    fn persist(&self, previous: &str, cfg: &crate::models::DriveConfig) -> Result<(), String> {
        let guard = self.runtime.lock().map_err(|e| e.to_string())?;
        folio_core::drive::persist_token(&guard.as_ref().ok_or("库尚未初始化")?.db, previous, cfg)
    }
}
