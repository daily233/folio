use folio_core::documents::{pdf_chunk, preview, DocumentPreview};
use std::path::Path;
type Result<T> = std::result::Result<T, String>;
#[tauri::command]
pub async fn read_pdf_chunk(
    state: tauri::State<'_, crate::AppState>,
    path: String,
    offset: u64,
    length: u32,
) -> Result<tauri::ipc::Response> {
    let root = state
        .runtime
        .lock()
        .map_err(|e| e.to_string())?
        .as_ref()
        .ok_or("未初始化")?
        .root_path
        .clone();
    tauri::async_runtime::spawn_blocking(move || {
        pdf_chunk(&root, Path::new(&path), offset, length).map(tauri::ipc::Response::new)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn read_document_preview(path: String) -> Result<DocumentPreview> {
    tauri::async_runtime::spawn_blocking(move || preview(Path::new(&path)))
        .await
        .map_err(|e| e.to_string())?
}
