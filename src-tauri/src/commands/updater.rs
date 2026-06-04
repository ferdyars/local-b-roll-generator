use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Clone, Serialize)]
pub struct UpdateInfo {
    pub version: String,
    pub date: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateProgress {
    pub event: String, // Started | Progress | Finished | Installing
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: u32,
    pub speed_mbps: Option<f64>,
    pub eta_secs: Option<u64>,
}

fn parse_endpoints_env() -> Option<Vec<tauri::Url>> {
    let raw = std::env::var("LSG_UPDATER_ENDPOINTS").ok()?;
    let endpoints = raw
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| tauri::Url::parse(s).ok())
        .collect::<Vec<_>>();

    (!endpoints.is_empty()).then_some(endpoints)
}

fn pubkey_env() -> Option<String> {
    std::env::var("LSG_UPDATER_PUBKEY").ok().and_then(|s| {
        let trimmed = s.trim().to_string();
        (!trimmed.is_empty()).then_some(trimmed)
    })
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let mut builder = app.updater_builder();

    if let Some(endpoints) = parse_endpoints_env() {
        builder = builder
            .endpoints(endpoints)
            .map_err(|e| format!("Invalid updater endpoints: {e}"))?;
    }
    if let Some(pubkey) = pubkey_env() {
        builder = builder.pubkey(pubkey);
    }

    let updater = builder
        .build()
        .map_err(|e| format!("Failed to build updater: {e}"))?;

    let update = updater
        .check()
        .await
        .map_err(|e| format!("Failed to check updates: {e}"))?;

    Ok(update.map(|u| UpdateInfo {
        version: u.version,
        date: u.date.map(|d| d.to_string()),
        notes: u.body,
    }))
}

#[tauri::command]
pub async fn download_and_install_update(app: AppHandle) -> Result<(), String> {
    let mut builder = app.updater_builder();

    if let Some(endpoints) = parse_endpoints_env() {
        builder = builder
            .endpoints(endpoints)
            .map_err(|e| format!("Invalid updater endpoints: {e}"))?;
    }
    if let Some(pubkey) = pubkey_env() {
        builder = builder.pubkey(pubkey);
    }

    let updater = builder
        .build()
        .map_err(|e| format!("Failed to build updater: {e}"))?;

    let update = updater
        .check()
        .await
        .map_err(|e| format!("Failed to check updates: {e}"))?
        .ok_or_else(|| "No update available".to_string())?;

    let mut downloaded: u64 = 0;
    let mut total: Option<u64> = None;
    let mut started_at = std::time::Instant::now();
    let mut started_emitted = false;

    update
        .download_and_install(
            |chunk_length, content_length| {
                if !started_emitted {
                    downloaded = 0;
                    total = content_length;
                    started_at = std::time::Instant::now();
                    started_emitted = true;
                    let _ = app.emit(
                        "update-progress",
                        UpdateProgress {
                            event: "Started".to_string(),
                            downloaded_bytes: 0,
                            total_bytes: total,
                            percent: 0,
                            speed_mbps: None,
                            eta_secs: None,
                        },
                    );
                } else if total.is_none() && content_length.is_some() {
                    total = content_length;
                }

                downloaded = downloaded.saturating_add(chunk_length as u64);

                let elapsed = started_at.elapsed().as_secs_f64().max(0.001);
                let speed_bps = downloaded as f64 / elapsed;
                let speed_mbps = (speed_bps / (1024.0 * 1024.0)).max(0.0);

                let (percent, eta_secs) = if let Some(t) = total {
                    let pct = ((downloaded as f64 / t as f64) * 100.0)
                        .clamp(0.0, 100.0)
                        .round() as u32;
                    let remaining = t.saturating_sub(downloaded) as f64;
                    let eta = if speed_bps > 1.0 {
                        Some((remaining / speed_bps).round().max(0.0) as u64)
                    } else {
                        None
                    };
                    (pct, eta)
                } else {
                    (0, None)
                };

                let _ = app.emit(
                    "update-progress",
                    UpdateProgress {
                        event: "Progress".to_string(),
                        downloaded_bytes: downloaded,
                        total_bytes: total,
                        percent,
                        speed_mbps: Some(speed_mbps),
                        eta_secs,
                    },
                );
            },
            || {},
        )
        .await
        .map_err(|e| format!("Failed to download/install update: {e}"))?;

    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            event: "Finished".to_string(),
            downloaded_bytes: downloaded,
            total_bytes: total,
            percent: 100,
            speed_mbps: None,
            eta_secs: Some(0),
        },
    );

    let _ = app.emit(
        "update-progress",
        UpdateProgress {
            event: "Installing".to_string(),
            downloaded_bytes: downloaded,
            total_bytes: total,
            percent: 100,
            speed_mbps: None,
            eta_secs: Some(0),
        },
    );

    // Request restart (non-diverging). Updater may already trigger exit on some platforms.
    app.request_restart();

    Ok(())
}

