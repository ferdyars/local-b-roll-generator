use std::path::PathBuf;
use tauri::{AppHandle, Manager};

pub enum Tool {
    YtDlp,
    Ffmpeg,
    FasterWhisper,
    WhisperxAlign,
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

