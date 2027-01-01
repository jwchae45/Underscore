//! Which of the programs that share a library reads its papers in the background, or changes it for
//! an AI app.

use crate::error::{io_at, CoreError};
use std::fs::{File, TryLockError};
use std::path::Path;

/// Held by the app for as long as it runs.
const APP_FILE: &str = "app.lock";
/// Held by the one of the other programs that reads.
const READER_FILE: &str = "reader.lock";
/// Held for one change that an AI app asks for, or for taking one back.
const CHANGE_FILE: &str = "change.lock";
/// Held while the list of what was taken back is read and written.
const UNDONE_FILE: &str = "undone.lock";

/// Lasts until it is dropped. The system ends it with the program, also when that crashes.
pub struct Turn {
    _file: File,
}

impl Turn {
    /// `None` when another instance of the app has it.
    pub fn of_app(app_config_dir: &Path) -> Result<Option<Turn>, CoreError> {
        take(&app_config_dir.join(APP_FILE))
    }

    /// `None` when another program is reading.
    pub fn of_reader(app_config_dir: &Path) -> Result<Option<Turn>, CoreError> {
        take(&app_config_dir.join(READER_FILE))
    }

    /// Waits for the change that is under way.
    pub async fn of_change(app_config_dir: &Path) -> Result<Turn, CoreError> {
        let path = app_config_dir.join(CHANGE_FILE);
        let wait = tokio::task::spawn_blocking(move || wait_for(&path));
        wait.await.map_err(|e| CoreError::Io(e.to_string()))?
    }

    /// Waits for the one who has it, which takes no longer than writing a small file.
    pub fn of_undone(app_config_dir: &Path) -> Result<Turn, CoreError> {
        wait_for(&app_config_dir.join(UNDONE_FILE))
    }

    pub fn is_app_running(app_config_dir: &Path) -> Result<bool, CoreError> {
        Ok(Turn::of_app(app_config_dir)?.is_none())
    }
}

fn open(path: &Path) -> Result<File, CoreError> {
    let mut options = File::options();
    let file = options.create(true).truncate(false).write(true).open(path);
    file.map_err(|e| io_at(path, e))
}

fn wait_for(path: &Path) -> Result<Turn, CoreError> {
    let file = open(path)?;
    file.lock().map_err(|e| io_at(path, e))?;
    Ok(Turn { _file: file })
}

fn take(path: &Path) -> Result<Option<Turn>, CoreError> {
    let file = open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Turn { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(io_at(path, e)),
    }
}
