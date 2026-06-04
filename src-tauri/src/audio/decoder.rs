use std::path::Path;
use std::process::Command;

use crate::audio::preprocess::preprocess;

/// Decode any audio/video file to f32 PCM, mono, 16kHz — the format whisper.cpp
/// requires — using the bundled ffmpeg.
///
/// We decode via ffmpeg (not symphonia) on purpose: ffmpeg honors the container
/// edit list / encoder priming delay, so the decoded stream lines up with what
/// a media player produces. Symphonia (0.5.x) does NOT trim AAC/MP4 priming —
/// even with `enable_gapless` — which introduced a constant ~64-132ms offset
/// (subtitles uniformly late) for lossy inputs like yt-dlp `.m4a` and MP3.
pub fn decode_audio_to_pcm(file_path: &str, ffmpeg: &Path) -> Result<Vec<f32>, String> {
    let output = Command::new(ffmpeg)
        .args(["-hide_banner", "-loglevel", "error", "-i"])
        .arg(file_path)
        // -vn: ignore any video stream; output 16kHz mono 32-bit float PCM to stdout.
        .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "f32le", "-"])
        .output()
        .map_err(|e| format!("Failed to run ffmpeg: {e}"))?;

    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("ffmpeg decode failed: {}", err.trim()));
    }

    if output.stdout.len() < 4 {
        return Err("ffmpeg produced no audio samples".to_string());
    }

    let mut samples: Vec<f32> = output
        .stdout
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();

    // Light HPF/LPF + normalization, same as before, on the 16kHz stream.
    preprocess(&mut samples, 16000.0);
    Ok(samples)
}
