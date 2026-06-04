use serde::Deserialize;
use std::fs;

use crate::subtitle;
use crate::whisper::engine::Segment;

#[derive(Debug, Deserialize)]
pub struct ExportRequest {
    pub segments: Vec<Segment>,
    pub format: String,
    pub file_path: String,
}

#[tauri::command]
pub async fn export_subtitle(request: ExportRequest) -> Result<String, String> {
    let content = match request.format.as_str() {
        "srt" => subtitle::srt::generate(&request.segments),
        "vtt" => subtitle::vtt::generate(&request.segments),
        "ass" => subtitle::ass::generate(&request.segments),
        "txt" => subtitle::txt::generate(&request.segments),
        _ => return Err(format!("Unsupported format: {}", request.format)),
    };

    fs::write(&request.file_path, &content)
        .map_err(|e| format!("Failed to write file: {}", e))?;

    Ok(format!(
        "Exported {} segments to {}",
        request.segments.len(),
        request.file_path
    ))
}
