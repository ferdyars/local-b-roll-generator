use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Mutex;

use crate::audio::decoder;
use crate::models::downloader;
use crate::runtime_tools::{resolve_tool_cmd, Tool};
use crate::whisper::engine::{self, Segment, TranscriptionMode};

/// Shared state for cancellation
pub struct TranscriptionState {
    pub is_running: Arc<AtomicBool>,
    pub cancel_flag: Arc<AtomicBool>,
    pub segments: Arc<Mutex<Vec<Segment>>>,
}

impl Default for TranscriptionState {
    fn default() -> Self {
        Self {
            is_running: Arc::new(AtomicBool::new(false)),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            segments: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EngineBackend {
    Whisper,       // current whisper-rs engine
    FasterWhisper, // external faster-whisper sidecar
}

impl Default for EngineBackend {
    fn default() -> Self {
        EngineBackend::Whisper
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct TranscriptionRequest {
    pub file_path: String,
    pub model_name: String,
    pub language: String,
    pub mode: String, // "word" or "sentence"
    pub custom_rules_json: Option<String>,
    #[serde(default)]
    pub engine: EngineBackend,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranscriptionProgress {
    pub stage: String,
    pub progress: u32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TranscriptionResult {
    pub segments: Vec<Segment>,
    pub duration_ms: u64,
}

#[tauri::command]
pub async fn start_transcription(
    app: AppHandle,
    request: TranscriptionRequest,
) -> Result<TranscriptionResult, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;

    // Check model
    let model_path = downloader::get_model_path(&app_data_dir, &request.model_name)
        .ok_or_else(|| format!("Model '{}' not downloaded. Please download it first.", request.model_name))?;

    let model_path_str = model_path
        .to_str()
        .ok_or("Invalid model path")?
        .to_string();

    // Stage 1: Decode audio
    let _ = app.emit(
        "transcription-progress",
        TranscriptionProgress {
            stage: "decoding".to_string(),
            progress: 10,
            message: "Decoding audio file...".to_string(),
        },
    );

    let file_path = request.file_path.clone();
    let ffmpeg_path = resolve_tool_cmd(&app, Tool::Ffmpeg);
    let samples =
        tokio::task::spawn_blocking(move || decoder::decode_audio_to_pcm(&file_path, &ffmpeg_path))
            .await
            .map_err(|e| format!("Task error: {}", e))?
            .map_err(|e| format!("Audio decode error: {}", e))?;

    let _ = app.emit(
        "transcription-progress",
        TranscriptionProgress {
            stage: "decoding".to_string(),
            progress: 30,
            message: format!("Audio decoded: {:.1}s of audio", samples.len() as f64 / 16000.0),
        },
    );

    // Stage 2: Transcribe
    let _ = app.emit(
        "transcription-progress",
        TranscriptionProgress {
            stage: "transcribing".to_string(),
            progress: 40,
            message: "Starting transcription...".to_string(),
        },
    );

    let mut mode = match request.mode.as_str() {
        "word" => TranscriptionMode::Word,
        "custom" => TranscriptionMode::Custom,
        _ => TranscriptionMode::Sentence,
    };

    let mut parsed_rules: Option<Vec<engine::TimeRule>> = None;
    if mode == TranscriptionMode::Custom {
        if let Some(json_str) = &request.custom_rules_json {
            match serde_json::from_str::<Vec<engine::TimeRule>>(json_str) {
                Ok(rules) => {
                    parsed_rules = Some(rules);
                }
                Err(e) => {
                    // Fallback to sentence on parse error
                    eprintln!("Failed to parse custom rules: {}", e);
                    mode = TranscriptionMode::Sentence;
                }
            }
        } else {
            mode = TranscriptionMode::Sentence;
        }
    }

    let language = request.language.clone();
    let engine_backend = request.engine.clone();
    let start_time = std::time::Instant::now();

    let segments = tokio::task::spawn_blocking(move || match engine_backend {
        EngineBackend::Whisper => {
            engine::transcribe(&model_path_str, &samples, &language, &mode, parsed_rules)
        }
        EngineBackend::FasterWhisper => {
            // Placeholder: for now fallback to internal engine
            engine::transcribe(&model_path_str, &samples, &language, &mode, parsed_rules)
        }
    })
    .await
    .map_err(|e| format!("Task error: {}", e))?
    .map_err(|e| format!("Transcription error: {}", e))?;

    let duration_ms = start_time.elapsed().as_millis() as u64;

    let _ = app.emit(
        "transcription-progress",
        TranscriptionProgress {
            stage: "complete".to_string(),
            progress: 100,
            message: format!(
                "Done! {} segments in {:.1}s",
                segments.len(),
                duration_ms as f64 / 1000.0
            ),
        },
    );

    Ok(TranscriptionResult {
        segments,
        duration_ms,
    })
}

#[tauri::command]
pub async fn cancel_transcription() -> Result<String, String> {
    // Note: Full cancellation requires cooperative checking in whisper-rs
    // For now, this is a placeholder that can be enhanced
    Ok("Cancellation requested".to_string())
}
