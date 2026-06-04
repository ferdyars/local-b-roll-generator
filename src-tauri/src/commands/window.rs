use tauri::{AppHandle, Manager};

#[derive(Clone, Copy)]
enum SnapDirection {
    Left,
    Right,
}

impl SnapDirection {
    fn parse(s: &str) -> Option<Self> {
        match s {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }
}

/// Snap the main window to the left/right half of the current monitor.
#[tauri::command]
pub async fn snap_window(app: AppHandle, direction: String) -> Result<(), String> {
    let dir = SnapDirection::parse(direction.as_str())
        .ok_or_else(|| "Invalid direction (expected 'left' or 'right')".to_string())?;

    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window not found".to_string())?;

    let monitor = window
        .current_monitor()
        .map_err(|e| format!("Failed to get current monitor: {e}"))?
        .ok_or_else(|| "No active monitor".to_string())?;

    let scale = window
        .scale_factor()
        .map_err(|e| format!("Failed to get scale factor: {e}"))?;

    let monitor_pos = monitor.position().to_logical::<f64>(scale);
    let monitor_size = monitor.size().to_logical::<f64>(scale);

    let half_width = (monitor_size.width / 2.0).max(200.0);
    let height = monitor_size.height.max(200.0);

    let x = match dir {
        SnapDirection::Left => monitor_pos.x,
        SnapDirection::Right => monitor_pos.x + half_width,
    };
    let y = monitor_pos.y;

    window
        .set_position(tauri::LogicalPosition::new(x, y))
        .map_err(|e| format!("Failed to set window position: {e}"))?;
    window
        .set_size(tauri::LogicalSize::new(half_width, height))
        .map_err(|e| format!("Failed to set window size: {e}"))?;

    Ok(())
}

