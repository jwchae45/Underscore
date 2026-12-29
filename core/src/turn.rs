//! Which of the programs that share a library reads its papers in the background.

use crate::error::{io_at, CoreError};
use std::fs::{File, TryLockError};
use std::path::Path;

/// Held by the app for as long as it runs.
const APP_FILE: &str = "app.lock";
/// Held by the one of the other programs that reads.
const READER_FILE: &str = "reader.lock";

/// Lasts until it is dropped. The system ends it with the program, also when that crashes.
pub(crate) struct Turn {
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

    pub fn is_app_running(app_config_dir: &Path) -> Result<bool, CoreError> {
        Ok(Turn::of_app(app_config_dir)?.is_none())
    }
}

fn take(path: &Path) -> Result<Option<Turn>, CoreError> {
    let mut options = File::options();
    let file = options.create(true).truncate(false).write(true).open(path);
    let file = file.map_err(|e| io_at(path, e))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Turn { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(io_at(path, e)),
    }
}
