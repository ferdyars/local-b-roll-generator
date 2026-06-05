use std::collections::HashMap;
use std::path::Path;
use serde::{Deserialize, Serialize};
use std::process::Command;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::runtime_tools::{resolve_tool, Tool};

#[derive(Debug, Clone, Serialize)]
pub struct YoutubeInfo {
    pub title: String,
    pub file_path: String,
    pub duration: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CacheEntry {
    pub title: String,
    #[serde(default)]
    #[serde(alias = "file_path")]
    pub audio_path: Option<String>,
    #[serde(default)]
    pub video_path: Option<String>,
}

fn load_cache(cache_path: &Path) -> HashMap<String, CacheEntry> {
    if let Ok(data) = std::fs::read_to_string(cache_path) {
        if let Ok(cache) = serde_json::from_str(&data) {
            return cache;
        }
    }
    HashMap::new()
}

fn save_cache(cache_path: &Path, cache: &HashMap<String, CacheEntry>) {
    if let Ok(data) = serde_json::to_string_pretty(cache) {
        let _ = std::fs::write(cache_path, data);
    }
}

fn extract_youtube_id(url: &str) -> Option<String> {
    if let Some(idx) = url.find("v=") {
        let id_part = &url[idx + 2..];
        let id = id_part.split('&').next().unwrap();
        return Some(id.to_string());
    }
    if let Some(idx) = url.find("youtu.be/") {
        let id_part = &url[idx + 9..];
        let id = id_part.split('?').next().unwrap();
        return Some(id.to_string());
    }
    if let Some(idx) = url.find("shorts/") {
        let id_part = &url[idx + 7..];
        let id = id_part.split('?').next().unwrap().split('&').next().unwrap();
        return Some(id.to_string());
    }
    None
}

/// Check if yt-dlp is available on the system
/// Download audio from YouTube URL using bundled yt-dlp
#[tauri::command]
pub async fn download_youtube_audio(
    app: AppHandle,
    url: String,
) -> Result<YoutubeInfo, String> {
    // Prefer bundled yt-dlp sidecar; fallback to system yt-dlp in dev.
    let sidecar = resolve_tool(&app, Tool::YtDlp);
    let ytdlp = if std::path::Path::new(&sidecar).exists() {
        sidecar.to_string_lossy().to_string()
    } else {
        "yt-dlp".to_string()
    };

    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;

    let downloads_dir = app_data_dir.join("downloads");
    if !downloads_dir.exists() {
        std::fs::create_dir_all(&downloads_dir)
            .map_err(|e| format!("Failed to create downloads dir: {}", e))?;
    }

    // Check cache
    let cache_file = downloads_dir.join("cache.json");
    let mut cache = load_cache(&cache_file);

    let video_id_opt = extract_youtube_id(&url);
    if let Some(video_id) = &video_id_opt {
        if let Some(entry) = cache.get(video_id) {
            if let Some(p) = entry.audio_path.clone() {
                if Path::new(&p).exists() {
                    let _ = app.emit(
                        "youtube-progress",
                        serde_json::json!({ "stage": "complete", "message": "Loaded from cache" }),
                    );
                    return Ok(YoutubeInfo {
                        title: entry.title.clone(),
                        file_path: p,
                        duration: String::new(),
                    });
                }
            }

            // If cache exists but file missing, clean it up.
            cache.remove(video_id);
            save_cache(&cache_file, &cache);
        }
    }

    let _ = app.emit(
        "youtube-progress",
        serde_json::json!({ "stage": "fetching", "message": "Fetching video info..." }),
    );

    // First, get video title
    let title_output = tokio::task::spawn_blocking({
        let ytdlp = ytdlp.clone();
        let url = url.clone();
        move || {
            Command::new(&ytdlp)
                .args(["--get-title", "--no-warnings", "--no-playlist", &url])
                .output()
        }
    })
    .await
    .map_err(|e| format!("Task error: {}", e))?
    .map_err(|e| format!("Failed to get video title: {}", e))?;

    let title = String::from_utf8_lossy(&title_output.stdout)
        .trim()
        .to_string();

    if title.is_empty() {
        return Err("Could not fetch video info. Please check the URL.".to_string());
    }

    let _ = app.emit(
        "youtube-progress",
        serde_json::json!({
            "stage": "downloading",
            "message": format!("Downloading: {}", title)
        }),
    );

    // Download best audio without ffmpeg translation (prefer Opus when available).
    // Opus (usually in .webm) is often smaller with great quality.
    // symphonia (features = ["all"]) should decode common containers/codecs without ffmpeg.
    let output_template = downloads_dir
        .join("%(id)s.%(ext)s")
        .to_string_lossy()
        .to_string();

    let download_output = tokio::task::spawn_blocking({
        let ytdlp = ytdlp.clone();
        let url = url.clone();
        let output_template = output_template.clone();
        move || {
            Command::new(&ytdlp)
                .args([
                    // Prefer Opus in webm, then m4a/aac, then any audio-only; finally
                    // fall back to a progressive format (e.g. 360p mp4) and let ffmpeg
                    // extract the audio. The /best fallback matters because YouTube's
                    // SABR experiment can strip audio-only streams while leaving a
                    // progressive format that still contains audio.
                    "-f",
                    "bestaudio[ext=webm][acodec=opus]/bestaudio[ext=m4a]/bestaudio/best",
                    "--no-warnings",
                    "--no-playlist",
                    "--print", "after_move:filepath", // print final path
                    "-o", &output_template,
                    &url,
                ])
                .output()
        }
    })
    .await
    .map_err(|e| format!("Task error: {}", e))?
    .map_err(|e| format!("Download failed: {}", e))?;

    if !download_output.status.success() {
        let stderr = String::from_utf8_lossy(&download_output.stderr);
        return Err(format!("Download failed: {}", stderr));
    }

    let file_path = String::from_utf8_lossy(&download_output.stdout)
        .trim()
        .to_string();

    if file_path.is_empty() || !Path::new(&file_path).exists() {
        return Err("Download completed but file not found".to_string());
    }

    // Standardize to WAV 16kHz mono for more stable decoding/transcription.
    // Gunakan ffmpeg sidecar (atau ffmpeg di PATH) agar kompatibel dengan semua codec yt-dlp.
    let ff_sidecar = resolve_tool(&app, Tool::Ffmpeg);
    let ffmpeg_path = if ff_sidecar.exists() {
        ff_sidecar
    } else {
        Path::new("ffmpeg").to_path_buf()
    };

    let stable_id = video_id_opt
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let wav_path = downloads_dir
        .join(format!("{stable_id}_mono16k.wav"))
        .to_string_lossy()
        .to_string();

    // Generate WAV only if missing (cache friendly)
    if !Path::new(&wav_path).exists() {
        let src_path = file_path.clone();
        let wav_path_clone = wav_path.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let status = Command::new(&ffmpeg_path)
                .args([
                    "-y",
                    "-i",
                    &src_path,
                    "-vn",
                    "-ac",
                    "1",
                    "-ar",
                    "16000",
                    "-sample_fmt",
                    "s16",
                    &wav_path_clone,
                ])
                .status()
                .map_err(|e| format!("Tidak dapat menjalankan ffmpeg: {e}"))?;

            if !status.success() {
                return Err("ffmpeg gagal mengonversi audio YouTube ke WAV".to_string());
            }

            Ok(())
        })
        .await
        .map_err(|e| format!("Task error: {e}"))??;
    }

    let _ = app.emit(
        "youtube-progress",
        serde_json::json!({ "stage": "complete", "message": "Audio downloaded successfully!" }),
    );

    // Save to cache
    if let Some(video_id) = video_id_opt {
        cache.insert(
            video_id,
            CacheEntry {
                title: title.clone(),
                audio_path: Some(wav_path.clone()),
                video_path: None,
            },
        );
        save_cache(&cache_file, &cache);
    }

    Ok(YoutubeInfo {
        title,
        file_path: wav_path,
        duration: String::new(),
    })
}

/// Download a progressive MP4 (video+audio) from YouTube URL using yt-dlp.
/// This intentionally avoids merge formats that require ffmpeg.
#[tauri::command]
pub async fn download_youtube_video(app: AppHandle, url: String) -> Result<YoutubeInfo, String> {
    let sidecar = resolve_tool(&app, Tool::YtDlp);
    let ytdlp = if std::path::Path::new(&sidecar).exists() {
        sidecar.to_string_lossy().to_string()
    } else {
        "yt-dlp".to_string()
    };

    // yt-dlp needs ffmpeg to merge DASH video+audio (YouTube no longer reliably
    // serves a progressive single file due to the SABR streaming experiment).
    // Point yt-dlp at the bundled ffmpeg if present; otherwise omit the flag so
    // yt-dlp finds ffmpeg on PATH.
    let ff = resolve_tool(&app, Tool::Ffmpeg);
    let ffmpeg_loc = if ff.exists() {
        Some(ff.to_string_lossy().to_string())
    } else {
        None
    };

    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;

    let downloads_dir = app_data_dir.join("downloads");
    if !downloads_dir.exists() {
        std::fs::create_dir_all(&downloads_dir)
            .map_err(|e| format!("Failed to create downloads dir: {}", e))?;
    }

    let cache_file = downloads_dir.join("cache.json");
    let mut cache = load_cache(&cache_file);

    let video_id_opt = extract_youtube_id(&url);
    if let Some(video_id) = &video_id_opt {
        if let Some(entry) = cache.get(video_id) {
            if let Some(p) = entry.video_path.clone() {
                if Path::new(&p).exists() {
                    return Ok(YoutubeInfo {
                        title: entry.title.clone(),
                        file_path: p,
                        duration: String::new(),
                    });
                }
            }
        }
    }

    let title_output = tokio::task::spawn_blocking({
        let ytdlp = ytdlp.clone();
        let url = url.clone();
        move || {
            Command::new(&ytdlp)
                .args(["--get-title", "--no-warnings", "--no-playlist", &url])
                .output()
        }
    })
    .await
    .map_err(|e| format!("Task error: {}", e))?
    .map_err(|e| format!("Failed to get video title: {}", e))?;

    let title = String::from_utf8_lossy(&title_output.stdout)
        .trim()
        .to_string();
    if title.is_empty() {
        return Err("Could not fetch video info. Please check the URL.".to_string());
    }

    let output_template = downloads_dir
        .join("%(id)s_video.%(ext)s")
        .to_string_lossy()
        .to_string();

    let download_output = tokio::task::spawn_blocking({
        let ytdlp = ytdlp.clone();
        let url = url.clone();
        let output_template = output_template.clone();
        let ffmpeg_loc = ffmpeg_loc.clone();
        move || {
            // Prefer a progressive MP4 (no merge); otherwise take best DASH
            // video+audio and merge; finally any best single file.
            let mut args: Vec<String> = vec![
                "-f".into(),
                "best[ext=mp4]/bestvideo*+bestaudio/best".into(),
                "--merge-output-format".into(),
                "mp4".into(),
            ];
            if let Some(loc) = &ffmpeg_loc {
                args.push("--ffmpeg-location".into());
                args.push(loc.clone());
            }
            args.extend([
                "--no-warnings".into(),
                "--no-playlist".into(),
                "--print".into(),
                "after_move:filepath".into(),
                "-o".into(),
                output_template.clone(),
                url.clone(),
            ]);
            Command::new(&ytdlp).args(&args).output()
        }
    })
    .await
    .map_err(|e| format!("Task error: {}", e))?
    .map_err(|e| format!("Download failed: {}", e))?;

    if !download_output.status.success() {
        let stderr = String::from_utf8_lossy(&download_output.stderr);
        return Err(format!("Download failed: {}", stderr));
    }

    let file_path = String::from_utf8_lossy(&download_output.stdout)
        .trim()
        .to_string();
    if file_path.is_empty() || !Path::new(&file_path).exists() {
        return Err("Download completed but file not found".to_string());
    }

    if let Some(video_id) = video_id_opt {
        let prev_audio = cache.get(&video_id).and_then(|e| e.audio_path.clone());
        cache.insert(
            video_id,
            CacheEntry {
                title: title.clone(),
                audio_path: prev_audio,
                video_path: Some(file_path.clone()),
            },
        );
        save_cache(&cache_file, &cache);
    }

    Ok(YoutubeInfo {
        title,
        file_path,
        duration: String::new(),
    })
}

/// Fetch existing YouTube subtitles using yt-dlp
#[tauri::command]
pub async fn fetch_youtube_subtitles(
    app: AppHandle,
    url: String,
    language: String,
) -> Result<YoutubeSubtitleResult, String> {
    let sidecar = resolve_tool(&app, Tool::YtDlp);
    let ytdlp = if std::path::Path::new(&sidecar).exists() {
        sidecar.to_string_lossy().to_string()
    } else {
        "yt-dlp".to_string()
    };

    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;

    let subs_dir = app_data_dir.join("subtitles");
    if !subs_dir.exists() {
        std::fs::create_dir_all(&subs_dir)
            .map_err(|e| format!("Failed to create subs dir: {}", e))?;
    }

    let output_template = subs_dir
        .join("%(id)s")
        .to_string_lossy()
        .to_string();

    let lang = if language == "auto" { "en".to_string() } else { language.clone() };

    // Try to download existing subtitles (both manual and auto-generated).
    // IMPORTANT: We must read the exact VTT filepath produced by yt-dlp.
    // Scanning the directory can pick up a stale file from another video.
    let output = tokio::task::spawn_blocking({
        let ytdlp = ytdlp.clone();
        let url = url.clone();
        let output_template = output_template.clone();
        let lang = lang.clone();
        move || {
            Command::new(&ytdlp)
                .args([
                    "--write-sub",
                    "--write-auto-sub",
                    "--sub-lang", &lang,
                    "--sub-format", "vtt",
                    "--skip-download",
                    "--no-warnings",
                    "--no-playlist",
                    "--print", "after_move:filepath",
                    "-o", &output_template,
                    &url,
                ])
                .output()
        }
    })
    .await
    .map_err(|e| format!("Task error: {}", e))?
    .map_err(|e| format!("yt-dlp failed: {}", e))?;

    // yt-dlp can print multiple paths; we want the VTT file.
    let stdout = String::from_utf8_lossy(&output.stdout);
    let subtitle_path = stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter(|l| l.to_lowercase().ends_with(".vtt"))
        .last()
        .map(std::path::PathBuf::from);

    match subtitle_path {
        Some(path) if path.exists() => {
            let content = std::fs::read_to_string(&path)
                .map_err(|e| format!("Failed to read subtitle file: {}", e))?;

            let segments = parse_vtt_to_segments(&content);

            // Clean up the downloaded file
            let _ = std::fs::remove_file(&path);

            Ok(YoutubeSubtitleResult {
                has_subtitles: true,
                segments,
                source: if output.status.success() {
                    "youtube".to_string()
                } else {
                    "none".to_string()
                },
            })
        }
        _ => Ok(YoutubeSubtitleResult {
            has_subtitles: false,
            segments: vec![],
            source: "none".to_string(),
        }),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct YoutubeSubtitleResult {
    pub has_subtitles: bool,
    pub segments: Vec<crate::whisper::engine::Segment>,
    pub source: String,
}

/// Parse VTT content into Segment structs
fn parse_vtt_to_segments(content: &str) -> Vec<crate::whisper::engine::Segment> {
    use crate::whisper::engine::Segment;

    let mut segments: Vec<Segment> = Vec::new();
    let mut index = 1;

    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i].trim();

        // Look for timestamp lines: 00:00:01.000 --> 00:00:03.500
        if line.contains("-->") {
            let parts: Vec<&str> = line.split("-->").collect();
            if parts.len() == 2 {
                let start_ms = parse_vtt_timestamp(parts[0].trim());
                let end_ms = parse_vtt_timestamp(parts[1].trim().split_whitespace().next().unwrap_or(""));

                if let (Some(start), Some(end)) = (start_ms, end_ms) {
                    // Collect text lines until empty line
                    let mut text_lines = Vec::new();
                    i += 1;
                    while i < lines.len() && !lines[i].trim().is_empty() {
                        let text = lines[i].trim();
                        // Remove VTT tags like <c> </c> <00:00:01.000>
                        let clean = text
                            .replace(|c: char| c == '<' || c == '>', " ")
                            .split_whitespace()
                            .filter(|w| !w.starts_with("00:") && !w.starts_with('/') && w != &"c")
                            .collect::<Vec<_>>()
                            .join(" ");
                        if !clean.is_empty() {
                            text_lines.push(clean);
                        }
                        i += 1;
                    }

                    let text = text_lines.join(" ").trim().to_string();

                    // Avoid duplicate segments (YouTube VTT often has overlapping cues)
                    if !text.is_empty() {
                        let is_duplicate = segments.last().map_or(false, |last: &Segment| {
                            last.text == text
                        });
                        if !is_duplicate {
                            segments.push(Segment {
                                index,
                                start_ms: start,
                                end_ms: end,
                                text,
                            });
                            index += 1;
                        }
                    }
                }
            }
        }
        i += 1;
    }

    segments
}

/// Parse a VTT timestamp (HH:MM:SS.mmm or MM:SS.mmm) to milliseconds
fn parse_vtt_timestamp(ts: &str) -> Option<i64> {
    let parts: Vec<&str> = ts.split(':').collect();
    match parts.len() {
        3 => {
            let hours: i64 = parts[0].parse().ok()?;
            let minutes: i64 = parts[1].parse().ok()?;
            let sec_parts: Vec<&str> = parts[2].split('.').collect();
            let seconds: i64 = sec_parts.first()?.parse().ok()?;
            let millis: i64 = sec_parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            Some(hours * 3_600_000 + minutes * 60_000 + seconds * 1_000 + millis)
        }
        2 => {
            let minutes: i64 = parts[0].parse().ok()?;
            let sec_parts: Vec<&str> = parts[1].split('.').collect();
            let seconds: i64 = sec_parts.first()?.parse().ok()?;
            let millis: i64 = sec_parts.get(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            Some(minutes * 60_000 + seconds * 1_000 + millis)
        }
        _ => None,
    }
}
