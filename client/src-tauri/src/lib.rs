//! The Tauri shell: one `Core` in managed state and one command per core method.

mod commands;
mod printing;
#[cfg(windows)]
mod shared_memory;
mod updates;

use underscore_core::credentials::CredentialBackend;
use underscore_core::{Config, Core};
use tauri::{Emitter, Manager};

pub struct AppState {
    pub core: Core,
}

/// Tauri turns this off together with the zoom hotkeys, and WebView2 then drops a touchpad pinch
/// instead of sending it to the page as wheel events.
#[cfg(windows)]
fn pass_pinch_to_page(webview: &tauri::webview::PlatformWebview) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings5;
    use windows_core::Interface;
    unsafe {
        let settings = webview.controller().CoreWebView2()?.Settings()?;
        settings.cast::<ICoreWebView2Settings5>()?.SetIsPinchZoomEnabled(true)
    }
}

pub fn run() {
    tauri::Builder::default()
        // First, so that a second start ends before the other plugins and the core run.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            for window in app.webview_windows().values() {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let paths = app.path();
            let app_config_dir = paths.app_config_dir().or_else(|_| {
                Config::default_config_dir(&app.config().identifier)
                    .ok_or(tauri::Error::UnknownPath)
            })?;
            // Development seams: a fixed papers folder and a file-backed credential store for
            // machines without an OS keychain (headless Linux). Release builds ignore both.
            let credentials = match std::env::var_os("UNDERSCORE_CREDENTIALS_FILE") {
                Some(path) if cfg!(debug_assertions) => {
                    CredentialBackend::File { path: path.into() }
                }
                _ => CredentialBackend::Keyring,
            };
            let config = Config {
                app_config_dir,
                papers_dir_override: if cfg!(debug_assertions) {
                    std::env::var_os("UNDERSCORE_PAPERS_DIR").map(Into::into)
                } else {
                    None
                },
                credentials,
                semantic_scholar_url: None,
                bundled_dir: paths.resource_dir().ok(),
                app_version: app.package_info().version.to_string(),
            };
            let core = tauri::async_runtime::block_on(Core::start(config));
            let (window, reader) = (app.handle().clone(), core.clone());
            tauri::async_runtime::spawn(async move {
                let tell = |read| {
                    let _ = window.emit("background-read", read);
                };
                reader.background().run(tell).await;
            });
            commands::back_up(app.handle().clone(), core.clone());
            app.manage(AppState { core });
            app.manage(printing::Printer::default());
            app.manage(updates::Fetched::default());
            #[cfg(windows)]
            for window in app.webview_windows().values() {
                window.with_webview(|webview| {
                    let _ = pass_pinch_to_page(&webview);
                })?;
            }
            Ok(())
        })
        .invoke_handler(commands::handler())
        .run(tauri::generate_context!())
        .expect("error while running Underscore");
}
