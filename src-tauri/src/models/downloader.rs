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

/// The built-in models downloadable from the ggerganov/whisper.cpp repo.
fn known_models() -> Vec<(&'static str, &'static str, u64)> {
    vec![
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
    ]
}

/// Combine the built-in model list with any extra `ggml-*.bin` files present on
/// disk (e.g. an imported, converted Indonesian model). Pure function so it can
/// be unit-tested. `present` is `(filename, size_mb)` for each ggml file found.
pub fn build_model_list(known: &[(&str, &str, u64)], present: &[(String, u64)]) -> Vec<ModelInfo> {
    let mut out = Vec::new();
    for (name, filename, size_mb) in known {
        let downloaded = present.iter().any(|(f, _)| f == filename);
        out.push(ModelInfo {
            name: name.to_string(),
            filename: filename.to_string(),
            size_mb: *size_mb,
            downloaded,
        });
    }

    let known_files: Vec<&str> = known.iter().map(|(_, f, _)| *f).collect();
    for (filename, size_mb) in present {
        if known_files.contains(&filename.as_str()) {
            continue;
        }
        if let Some(name) = filename
            .strip_prefix("ggml-")
            .and_then(|s| s.strip_suffix(".bin"))
        {
            out.push(ModelInfo {
                name: name.to_string(),
                filename: filename.clone(),
                size_mb: *size_mb,
                downloaded: true,
            });
        }
    }
    out
}

/// List all available models (built-in + imported) with download status.
pub fn list_available_models(app_data_dir: &Path) -> Vec<ModelInfo> {
    let models_dir = get_models_dir(app_data_dir);

    let present: Vec<(String, u64)> = std::fs::read_dir(&models_dir)
        .ok()
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.starts_with("ggml-") && fname.ends_with(".bin") {
                let size_mb = entry
                    .metadata()
                    .ok()
                    .map(|m| m.len() / (1024 * 1024))
                    .unwrap_or(0);
                Some((fname, size_mb))
            } else {
                None
            }
        })
        .collect();

    build_model_list(&known_models(), &present)
}

/// Derive the destination filename for an imported model file. Ensures the
/// `ggml-<name>.bin` convention so `get_model_path` resolves it. Pure.
pub fn derive_imported_filename(source_path: &str) -> String {
    let stem = Path::new(source_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("model");
    let stem = stem.strip_prefix("ggml-").unwrap_or(stem);
    let sanitized: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let sanitized = if sanitized.is_empty() {
        "model".to_string()
    } else {
        sanitized
    };
    format!("ggml-{}.bin", sanitized)
}

/// Import (copy) an external GGML model file into the models directory.
/// Returns the model name usable for transcription.
pub fn import_model(app_data_dir: &Path, source_path: &str) -> Result<String, String> {
    if !Path::new(source_path).exists() {
        return Err(format!("File not found: {source_path}"));
    }
    let filename = derive_imported_filename(source_path);
    let models_dir = get_models_dir(app_data_dir);
    let dest = models_dir.join(&filename);
    std::fs::copy(source_path, &dest).map_err(|e| format!("Failed to import model: {e}"))?;
    let name = filename
        .strip_prefix("ggml-")
        .and_then(|s| s.strip_suffix(".bin"))
        .unwrap_or("model")
        .to_string();
    Ok(name)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_model_marked_downloaded_when_present() {
        let known = vec![("base", "ggml-base.bin", 142u64)];
        let present = vec![("ggml-base.bin".to_string(), 140u64)];
        let list = build_model_list(&known, &present);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "base");
        assert!(list[0].downloaded);
        // built-in size is preserved, not the on-disk size
        assert_eq!(list[0].size_mb, 142);
    }

    #[test]
    fn known_model_not_downloaded_when_absent() {
        let known = vec![("base", "ggml-base.bin", 142u64)];
        let list = build_model_list(&known, &[]);
        assert!(!list[0].downloaded);
    }

    #[test]
    fn imported_model_is_appended_with_disk_size() {
        let known = vec![("base", "ggml-base.bin", 142u64)];
        let present = vec![
            ("ggml-base.bin".to_string(), 142u64),
            ("ggml-medium-id.bin".to_string(), 1480u64),
        ];
        let list = build_model_list(&known, &present);
        let imported = list.iter().find(|m| m.name == "medium-id").unwrap();
        assert!(imported.downloaded);
        assert_eq!(imported.filename, "ggml-medium-id.bin");
        assert_eq!(imported.size_mb, 1480);
    }

    #[test]
    fn non_ggml_files_are_ignored_as_custom() {
        let known: Vec<(&str, &str, u64)> = vec![];
        let present = vec![("notes.txt".to_string(), 1u64)];
        assert!(build_model_list(&known, &present).is_empty());
    }

    #[test]
    fn derive_filename_keeps_ggml_named_input() {
        assert_eq!(
            derive_imported_filename("/x/converted/ggml-medium-id.bin"),
            "ggml-medium-id.bin"
        );
    }

    #[test]
    fn derive_filename_adds_prefix_and_sanitizes() {
        assert_eq!(derive_imported_filename("/x/my model.bin"), "ggml-my-model.bin");
        assert_eq!(derive_imported_filename("plain.bin"), "ggml-plain.bin");
    }
}
