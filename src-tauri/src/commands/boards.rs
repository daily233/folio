use crate::{
    commands::AppState,
    models::{Board, BoardItem},
};
use tauri::State;
#[tauri::command]
pub fn list_boards(state: State<'_, AppState>) -> Result<Vec<Board>, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("库尚未初始化")?
        .db
        .list_boards()
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn create_board(state: State<'_, AppState>, name: String) -> Result<String, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("库尚未初始化")?
        .db
        .create_board(name)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn rename_board(state: State<'_, AppState>, id: String, name: String) -> Result<(), String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("库尚未初始化")?
        .db
        .rename_board(id, name)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn delete_board(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("库尚未初始化")?
        .db
        .delete_board(id)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn get_board_detail(state: State<'_, AppState>, id: String) -> Result<Board, String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("库尚未初始化")?
        .db
        .get_board_detail(id)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn save_board_state(state: State<'_, AppState>, board: Board) -> Result<(), String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("库尚未初始化")?
        .db
        .save_board_state(board)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn add_assets_to_board(
    state: State<'_, AppState>,
    id: String,
    items: Vec<BoardItem>,
) -> Result<(), String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("库尚未初始化")?
        .db
        .add_assets_to_board(id, items)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn remove_board_items(
    state: State<'_, AppState>,
    id: String,
    ids: Vec<String>,
) -> Result<(), String> {
    let guard = state.runtime.lock().map_err(|e| e.to_string())?;
    guard
        .as_ref()
        .ok_or("库尚未初始化")?
        .db
        .remove_board_items(id, ids)
        .map_err(|e| e.to_string())
}
