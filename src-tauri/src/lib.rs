mod commands;
mod documents;
mod storage;
mod db {
    pub type VaultDb = folio_core::db::Database<crate::thumbnails::Cache>;
}
mod drag;
mod drive_sync;
use folio_core::models;
use folio_core::scanner;
mod media_server;
mod thumbnails;
mod updater;
mod watcher;

use commands::AppState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(windows)]
    let builder = builder.setup(|app| {
        use tauri::Manager;
        if let Ok(dir) = app.path().app_config_dir() {
            std::thread::spawn(move || refresh_icons(dir));
        }
        Ok(())
    });
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppState::new())
        .invoke_handler(tauri::generate_handler![
            commands::init_library,
            commands::network::discover,
            commands::network::site_search_url,
            commands::network::network_settings,
            commands::network::ingest,
            commands::get_storage_settings,
            commands::set_storage_modes,
            commands::switch_vault_directory,
            commands::disconnect_google_drive,
            commands::get_library,
            commands::boards::list_boards,
            commands::boards::create_board,
            commands::boards::rename_board,
            commands::boards::delete_board,
            commands::boards::get_board_detail,
            commands::boards::save_board_state,
            commands::boards::add_assets_to_board,
            commands::boards::remove_board_items,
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
            commands::copy_image_to_clipboard,
            commands::get_media_server_info,
            commands::get_thumbnail_cache,
            commands::change_thumbnail_cache,
            commands::clear_thumbnail_cache,
            commands::save_video_thumbnail_cache,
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

#[cfg(windows)]
fn refresh_icons(dir: std::path::PathBuf) {
    #[link(name = "shell32")]
    extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, first: *const (), second: *const ());
    }
    let marker = dir.join("icon-version");
    let version = env!("CARGO_PKG_VERSION");
    if std::fs::read_to_string(&marker).ok().as_deref() != Some(version) {
        // SHCNE_ASSOCCHANGED takes no item pointers.
        unsafe { SHChangeNotify(0x08000000, 0, std::ptr::null(), std::ptr::null()) };
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(marker, version);
    }
}
