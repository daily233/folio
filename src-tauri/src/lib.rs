mod documents;
mod storage;
mod commands;
mod db;
mod drag;
mod drive_sync;
mod models;
mod scanner;
mod updater;
mod watcher;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::init_library,
            commands::get_storage_settings,
            commands::switch_vault_directory,
            commands::disconnect_google_drive,
            commands::get_library,
            commands::rescan_library,
            commands::create_folder,
            commands::update_folder_style,
            commands::set_folder_cover,
            commands::delete_folder,
            commands::move_assets_to_folder,
            commands::update_asset_meta,
            commands::delete_assets,
            commands::import_files,
            commands::start_native_drag,
            commands::open_in_default_app,
            commands::reveal_in_explorer,
            commands::copy_file_to_clipboard,
            commands::save_video_cover,
            commands::save_captured_frame,
            commands::read_text_preview,
            documents::read_document_preview,
            documents::read_pdf_chunk,
            commands::update_drive_config,
            commands::start_google_oauth,
            commands::sync_drive_now,
            updater::get_app_version,
            updater::check_for_updates,
            updater::download_and_install_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Folio");
}
