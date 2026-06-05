use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Clone, Copy)]
pub enum Tool {
    YtDlp,
    Ffmpeg,
    FasterWhisper,
    WhisperxAlign,
}

/// The system binary name for a tool, used as a PATH fallback when the bundled
/// sidecar isn't present (e.g. during `cargo run` in dev).
fn system_name(tool: Tool) -> &'static str {
    match tool {
        Tool::YtDlp => "yt-dlp",
        Tool::Ffmpeg => "ffmpeg",
        Tool::FasterWhisper => "faster-whisper",
        Tool::WhisperxAlign => "whisperx-align",
    }
}

/// Resolve a tool to a runnable command: the bundled sidecar if it exists on
/// disk, otherwise the bare system binary name (resolved via PATH by Command).
pub fn resolve_tool_cmd(app: &AppHandle, tool: Tool) -> PathBuf {
    let bundled = resolve_tool(app, tool);
    if bundled.exists() {
        bundled
    } else {
        PathBuf::from(system_name(tool))
    }
}

pub fn resolve_tool(app: &AppHandle, tool: Tool) -> PathBuf {
    let resources = app
        .path()
        .resource_dir()
        .expect("failed to get resource dir");

    #[cfg(target_os = "macos")]
    let name = match tool {
        Tool::YtDlp => "yt-dlp-macos",
        Tool::Ffmpeg => "ffmpeg-macos",
        Tool::FasterWhisper => "faster-whisper-macos",
        Tool::WhisperxAlign => "whisperx-align-macos",
    };

    #[cfg(target_os = "windows")]
    let name = match tool {
        Tool::YtDlp => "yt-dlp-win.exe",
        Tool::Ffmpeg => "ffmpeg-win.exe",
        Tool::FasterWhisper => "faster-whisper-win.exe",
        Tool::WhisperxAlign => "whisperx-align-win.exe",
    };

    #[cfg(target_os = "linux")]
    let name = match tool {
        Tool::YtDlp => "yt-dlp-linux",
        Tool::Ffmpeg => "ffmpeg-linux",
        Tool::FasterWhisper => "faster-whisper-linux",
        Tool::WhisperxAlign => "whisperx-align-linux",
    };

    resources.join(name)
}

