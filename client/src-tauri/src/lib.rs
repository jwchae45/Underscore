//! The Tauri shell: one `Core` in managed state and one command per core method.

mod commands;
#[cfg(target_os = "linux")]
mod page_process;
mod printing;
#[cfg(windows)]
mod shared_memory;
mod updates;
mod window;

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

/// Tauri gives the window the small icon only, and Windows would draw the task bar with it, enlarged.
#[cfg(windows)]
fn set_icons(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows::Win32::UI::WindowsAndMessaging::{
        LoadImageW, SendMessageW, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXICON,
        SM_CXSMICON, WM_SETICON,
    };
    /// The number that `tauri-build` gives the icon in the program.
    const ICON: PCWSTR = PCWSTR(32512 as _);

    let hwnd = window.hwnd()?;
    for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        unsafe {
            let size = GetSystemMetricsForDpi(metric, GetDpiForWindow(hwnd));
            let program = GetModuleHandleW(None).ok().map(Into::into);
            let icon = LoadImageW(program, ICON, IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
            if let Ok(icon) = icon {
                let (kind, icon) = (WPARAM(kind as usize), LPARAM(icon.0 as isize));
                SendMessageW(hwnd, WM_SETICON, Some(kind), Some(icon));
            }
        }
    }
    Ok(())
}

pub fn run() {
    // glibc gives every thread a pool of its own, up to eight for each core, and each keeps what was
    // freed in it. Only the pools made after this count.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: it takes no pointer.
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 3);
    }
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
            let window_dir = app_config_dir.clone();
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
            // Not before what its page asks for is there.
            window::open(app, &window_dir)?;
            #[cfg(target_os = "linux")]
            for window in app.webview_windows().values() {
                let log = app.path().app_log_dir()?.join("window.log");
                window.with_webview(|webview| page_process::watch(&webview.inner(), log))?;
            }
            #[cfg(windows)]
            for window in app.webview_windows().values() {
                window.with_webview(|webview| {
                    let _ = pass_pinch_to_page(&webview);
                })?;
                set_icons(window)?;
            }
            Ok(())
        })
        .invoke_handler(commands::handler())
        .build(tauri::generate_context!())
        .expect("error while running Underscore")
        .run(|_, event| {
            if let tauri::RunEvent::Exit = event {
                underscore_core::pdf::unfinished::leave();
            }
        });
}
