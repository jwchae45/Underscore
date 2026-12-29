//! The window of the app, which has the background of its page before there is a page.

use crate::AppState;
use std::path::Path;
use tauri::{window::Color, App, State, WebviewWindowBuilder};
use underscore_core::{CoreError, ErrorDto};

const BACKGROUND_FILE: &str = "window-background.json";

pub fn open(app: &App, config_dir: &Path) -> tauri::Result<()> {
    let background: Option<[u8; 3]> = std::fs::read(config_dir.join(BACKGROUND_FILE))
        .ok()
        .and_then(|kept| serde_json::from_slice(&kept).ok());
    for config in &app.config().app.windows {
        let mut window = WebviewWindowBuilder::from_config(app.handle(), config)?;
        if let Some([red, green, blue]) = background {
            window = window.background_color(Color(red, green, blue, u8::MAX));
        }
        window.build()?;
    }
    Ok(())
}

/// Keeps the background of the page, red, green and blue, for the next start.
#[tauri::command]
pub async fn window_background_keep(
    state: State<'_, AppState>,
    color: [u8; 3],
) -> Result<(), ErrorDto> {
    let dir = &state.core.config().app_config_dir;
    let file = dir.join(BACKGROUND_FILE);
    let color = serde_json::to_vec(&color).map_err(CoreError::from)?;
    if std::fs::read(&file).is_ok_and(|kept| kept == color) {
        return Ok(());
    }
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(file, color))
        .map_err(|e| CoreError::Io(e.to_string()).into())
}
