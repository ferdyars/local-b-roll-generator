use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::runtime_tools::{resolve_tool, Tool};
use crate::whisper::engine::Segment;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignmentRequest {
    pub file_path: String,
    pub language: String,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlignmentResult {
    pub segments: Vec<Segment>,
}

#[tauri::command]
pub async fn align_segments(
    app: AppHandle,
    request: AlignmentRequest,
) -> Result<AlignmentResult, String> {
    // Resolve WhisperX aligner sidecar.
    let aligner = resolve_tool(&app, Tool::WhisperxAlign);

    // Contract we expect:
    // whisperx-align-<os> <audio_path> <language>
    // stdin: JSON { segments: [Segment] }
    // stdout: JSON { segments: [Segment] }
    let audio_path = request.file_path.clone();
    let language = request.language.clone();
    let input_json =
        serde_json::to_string(&serde_json::json!({ "segments": request.segments })).map_err(
            |e| format!("Failed to serialize alignment request: {e}"),
        )?;

    let output = tokio::task::spawn_blocking(move || {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let mut child = Command::new(&aligner)
            .arg(&audio_path)
            .arg(&language)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("Failed to spawn aligner: {e}"))?;

        if let Some(stdin) = child.stdin.as_mut() {
            stdin
                .write_all(input_json.as_bytes())
                .map_err(|e| format!("Failed to write to aligner stdin: {e}"))?;
        }

        let output = child
            .wait_with_output()
            .map_err(|e| format!("Failed to wait for aligner: {e}"))?;

        if !output.status.success() {
            return Err("Aligner exited with non-zero status".to_string());
        }

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        Ok(stdout)
    })
    .await
    .map_err(|e| format!("Task error: {e}"))??;

    let parsed: serde_json::Value =
        serde_json::from_str(&output).map_err(|e| format!("Invalid aligner JSON: {e}"))?;
    let aligned_segments: Vec<Segment> =
        serde_json::from_value(parsed.get("segments").cloned().unwrap_or_default())
            .map_err(|e| format!("Failed to parse aligned segments: {e}"))?;

    Ok(AlignmentResult {
        segments: aligned_segments,
    })
}

