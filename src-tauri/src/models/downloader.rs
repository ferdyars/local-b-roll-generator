use futures_util::StreamExt;
use reqwest;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};

const HF_BASE_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub name: String,
    pub filename: String,
    pub size_mb: u64,
    pub downloaded: bool,
}

/// Get the models directory
pub fn get_models_dir(app_data_dir: &Path) -> PathBuf {
    let dir = app_data_dir.join("models");
    if !dir.exists() {
        std::fs::create_dir_all(&dir).ok();
    }
    dir
}

/// List all available models with download status
pub fn list_available_models(app_data_dir: &Path) -> Vec<ModelInfo> {
    let models_dir = get_models_dir(app_data_dir);

    let models = vec![
        ("tiny", "ggml-tiny.bin", 75),
        ("tiny.en", "ggml-tiny.en.bin", 75),
        ("base", "ggml-base.bin", 142),
        ("base.en", "ggml-base.en.bin", 142),
        ("small", "ggml-small.bin", 466),
        ("small.en", "ggml-small.en.bin", 466),
        ("medium", "ggml-medium.bin", 1500),
        ("medium.en", "ggml-medium.en.bin", 1500),
        ("large-v3", "ggml-large-v3.bin", 3000),
        ("large-v3-turbo", "ggml-large-v3-turbo.bin", 1600),
    ];

    models
        .into_iter()
        .map(|(name, filename, size_mb)| {
            let downloaded = models_dir.join(filename).exists();
            ModelInfo {
                name: name.to_string(),
                filename: filename.to_string(),
                size_mb,
                downloaded,
            }
        })
        .collect()
}

/// Get the path to a downloaded model
pub fn get_model_path(app_data_dir: &Path, model_name: &str) -> Option<PathBuf> {
    let models_dir = get_models_dir(app_data_dir);
    let filename = format!("ggml-{}.bin", model_name);
    let path = models_dir.join(&filename);
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

/// Download a model from Hugging Face with progress events
pub async fn download_model(
    app_handle: &AppHandle,
    app_data_dir: &Path,
    model_name: &str,
) -> Result<String, String> {
    let filename = format!("ggml-{}.bin", model_name);
    let url = format!("{}/{}", HF_BASE_URL, filename);
    let models_dir = get_models_dir(app_data_dir);
    let dest_path = models_dir.join(&filename);
    // Check if already downloaded
    if dest_path.exists() {
        return Ok(format!("Model {} already downloaded", model_name));
    }

    let client = reqwest::Client::builder()
        .user_agent("local-subtitle-generator/1.0 (Tauri/Rust)")
        .build()
        .map_err(|e| format!("Failed to build client: {}", e))?;

    let response = client
        .get(&url)
        .send()
        .await
        .map_err(|e| format!("Failed to download model: {}", e))?;

    if !response.status().is_success() {
        return Err(format!(
            "Failed to download model: HTTP {}",
            response.status()
        ));
    }

    let total_size = response.content_length().unwrap_or(0);
    let mut downloaded: u64 = 0;

    // Write to a temp file first, then rename
    let temp_path = dest_path.with_extension("tmp");
    let mut file = tokio::fs::File::create(&temp_path)
        .await
        .map_err(|e| format!("Failed to create file: {}", e))?;

    let mut stream = response.bytes_stream();
    let start_time = std::time::Instant::now();
    let mut last_update_time = std::time::Instant::now();

    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| format!("Download error: {}", e))?;
        tokio::io::AsyncWriteExt::write_all(&mut file, &chunk)
            .await
            .map_err(|e| format!("Write error: {}", e))?;

        downloaded += chunk.len() as u64;

        // Update progress UI every 0.25 seconds to avoid flooding the IPC bridge
        if last_update_time.elapsed().as_millis() >= 250 || downloaded == total_size || downloaded == 0 {
            let elapsed_total = start_time.elapsed().as_secs_f64();
            let speed_bps = if elapsed_total > 0.0 {
                downloaded as f64 / elapsed_total
            } else {
                0.0
            };
            
            let speed_mbps = speed_bps / (1024.0 * 1024.0);
            
            let eta_secs = if speed_bps > 0.0 {
                let bytes_remaining = total_size.saturating_sub(downloaded);
                (bytes_remaining as f64 / speed_bps) as u64
            } else {
                0
            };

            let progress = if total_size > 0 {
                (downloaded as f64 / total_size as f64 * 100.0) as u32
            } else {
                0
            };

            // Emit progress event
            let _ = app_handle.emit(
                "model-download-progress",
                serde_json::json!({
                    "model": model_name,
                    "progress": progress,
                    "downloaded_mb": downloaded / (1024 * 1024),
                    "total_mb": total_size / (1024 * 1024),
                    "speed_mbps": speed_mbps,
                    "eta_secs": eta_secs,
                }),
            );
            
            last_update_time = std::time::Instant::now();
        }
    }

    // Rename temp file to final
    tokio::fs::rename(&temp_path, &dest_path)
        .await
        .map_err(|e| format!("Failed to finalize download: {}", e))?;

    Ok(format!("Model {} downloaded successfully", model_name))
}

/// Delete a downloaded model
pub fn delete_model(app_data_dir: &Path, model_name: &str) -> Result<String, String> {
    let filename = format!("ggml-{}.bin", model_name);
    let models_dir = get_models_dir(app_data_dir);
    let path = models_dir.join(&filename);

    if path.exists() {
        std::fs::remove_file(&path).map_err(|e| format!("Failed to delete model: {}", e))?;
        Ok(format!("Model {} deleted", model_name))
    } else {
        Err(format!("Model {} not found", model_name))
    }
}
