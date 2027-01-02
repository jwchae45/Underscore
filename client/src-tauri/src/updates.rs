//! Newer versions of the app, from the releases of its repository.

use tauri::{AppHandle, State};
use tauri_plugin_updater::{Error, Update, UpdaterExt};
use tokio::sync::Mutex;
use underscore_core::{CoreError, ErrorDto};

/// The installer of a newer version, checked against the key of the app.
#[derive(Default)]
pub struct Fetched(Mutex<Option<(Update, Vec<u8>)>>);

fn failed(error: Error) -> ErrorDto {
    CoreError::Network(error.to_string()).into()
}

/// Looks for a newer version and fetches it. Gives its number, or `None` when there is none.
#[tauri::command]
pub async fn update_fetch(
    app: AppHandle,
    fetched: State<'_, Fetched>,
) -> Result<Option<String>, ErrorDto> {
    // A build of a developer has the number of the version it leads to.
    if cfg!(debug_assertions) {
        return Ok(None);
    }
    let mut fetched = fetched.0.lock().await;
    let found = match app.updater().map_err(failed)?.check().await {
        // Not every version is released for every system.
        Err(Error::TargetNotFound(_) | Error::TargetsNotFound(_)) => None,
        found => found.map_err(failed)?,
    };
    let Some(update) = found else {
        return Ok(None);
    };
    let version = update.version.clone();
    let is_here = fetched
        .as_ref()
        .is_some_and(|(here, _)| here.version == version);
    if !is_here {
        let installer = update.download(|_, _| {}, || {}).await.map_err(failed)?;
        *fetched = Some((update, installer));
    }
    Ok(Some(version))
}

/// Ends the app, installs what was fetched and starts it again.
#[tauri::command]
pub async fn update_install(app: AppHandle, fetched: State<'_, Fetched>) -> Result<(), ErrorDto> {
    if let Some((update, installer)) = &*fetched.0.lock().await {
        // On Windows the installer ends the app in here.
        underscore_core::pdf::unfinished::leave();
        update.install(installer).map_err(failed)?;
        app.restart();
    }
    Ok(())
}
