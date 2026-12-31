//! The window of the app, which looks like its page before there is a page.

use crate::AppState;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::webview::NewWindowResponse;
use tauri::{
    window::Color, App, AppHandle, Manager, Runtime, State, Theme, Url, WebviewWindowBuilder,
};
use underscore_core::{CoreError, ErrorDto};

const LOOK_FILE: &str = "window-look.json";

#[derive(PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// Red, green and blue.
    background: [u8; 3],
    /// `None` follows the system.
    theme: Option<Theme>,
}

fn kept(config_dir: &Path) -> Option<Look> {
    serde_json::from_slice(&std::fs::read(config_dir.join(LOOK_FILE)).ok()?).ok()
}

/// Keeps a window on the page of the app, whose commands no other page may reach.
pub fn guarded<'a, R: Runtime, M: Manager<R>>(
    app: &AppHandle<R>,
    window: WebviewWindowBuilder<'a, R, M>,
) -> WebviewWindowBuilder<'a, R, M> {
    let served = app.config().build.dev_url.clone();
    let served = served.filter(|_| tauri::is_dev());
    window
        .on_navigation(move |url| match &served {
            Some(served) => url.origin() == served.origin(),
            None => is_bundled(url),
        })
        .on_new_window(|_, _| NewWindowResponse::Deny)
}

/// WebView2 knows no schemes of an app, so Tauri serves the page from a host there.
fn is_bundled(url: &Url) -> bool {
    match cfg!(windows) {
        true => url.scheme() == "http" && url.host_str() == Some("tauri.localhost"),
        false => url.scheme() == "tauri",
    }
}

pub fn open(app: &App, config_dir: &Path) -> tauri::Result<()> {
    let look = kept(config_dir);
    for config in &app.config().app.windows {
        let window = WebviewWindowBuilder::from_config(app.handle(), config)?;
        let mut window = guarded(app.handle(), window);
        if let Some(look) = &look {
            let [red, green, blue] = look.background;
            window = window
                .background_color(Color(red, green, blue, u8::MAX))
                .theme(look.theme);
        }
        // WebKitGTK holds the app for half a second when it has to draw a window whose page process
        // still starts, and that process waits for the app meanwhile.
        #[cfg(target_os = "linux")]
        {
            window = window.visible(false).on_page_load(|window, _| {
                let _ = window.show();
            });
        }
        window.build()?;
    }
    Ok(())
}

/// Keeps how the page looks for the next start.
#[tauri::command]
pub async fn window_look_keep(state: State<'_, AppState>, look: Look) -> Result<(), ErrorDto> {
    let dir = &state.core.config().app_config_dir;
    if kept(dir).as_ref() == Some(&look) {
        return Ok(());
    }
    let look = serde_json::to_vec(&look).map_err(CoreError::from)?;
    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(dir.join(LOOK_FILE), look))
        .map_err(|e| CoreError::Io(e.to_string()).into())
}
