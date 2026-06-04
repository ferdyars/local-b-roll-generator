use tauri::{AppHandle, Manager};

use crate::models::downloader;

#[tauri::command]
pub async fn list_models(app: AppHandle) -> Result<Vec<downloader::ModelInfo>, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;

    Ok(downloader::list_available_models(&app_data_dir))
}

#[tauri::command]
pub async fn download_model(app: AppHandle, model_name: String) -> Result<String, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;

    downloader::download_model(&app, &app_data_dir, &model_name).await
}

#[tauri::command]
pub async fn delete_model(app: AppHandle, model_name: String) -> Result<String, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;

    downloader::delete_model(&app_data_dir, &model_name)
}

#[tauri::command]
pub async fn import_model(app: AppHandle, file_path: String) -> Result<String, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;

    downloader::import_model(&app_data_dir, &file_path)
}

#[tauri::command]
pub async fn get_app_data_dir(app: AppHandle) -> Result<String, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;

    Ok(dir.to_string_lossy().to_string())
}
