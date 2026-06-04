#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use local_subtitle_generator::commands;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            commands::transcribe::start_transcription,
            commands::transcribe::cancel_transcription,
            commands::models::list_models,
            commands::models::download_model,
            commands::models::delete_model,
            commands::models::import_model,
            commands::models::get_app_data_dir,
            commands::export::export_subtitle,
            commands::youtube::download_youtube_audio,
            commands::youtube::download_youtube_video,
            commands::youtube::fetch_youtube_subtitles,
            commands::window::snap_window,
            commands::updater::check_update,
            commands::updater::download_and_install_update,
            commands::folders::open_downloads_folder,
            commands::alignment::align_segments,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
