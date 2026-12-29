//! The pointer file in the per-user config directory names the papers folder before any database
//! is open.

use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const POINTER_FILE: &str = "papers-folder.json";
const VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct PointerFile {
    version: u32,
    papers_dir: String,
}

pub fn pointer_path(app_config_dir: &Path) -> PathBuf {
    app_config_dir.join(POINTER_FILE)
}

/// `Ok(None)` when no folder has been chosen; `Err` when the file exists but cannot be read
/// as this app wrote it.
pub fn read(pointer_path: &Path) -> Result<Option<PathBuf>, CoreError> {
    let bytes = match std::fs::read(pointer_path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(CoreError::Io(format!(
                "the file recording your papers folder could not be read ({}): {e}",
                pointer_path.display()
            )))
        }
    };
    let parsed: PointerFile = serde_json::from_slice(&bytes).map_err(|e| {
        CoreError::Io(format!(
            "the file recording your papers folder is not readable as this app wrote it ({}): {e}",
            pointer_path.display()
        ))
    })?;
    if parsed.version != VERSION {
        return Err(CoreError::Io(format!(
            "the file recording your papers folder is version {} and this app writes version {VERSION} ({})",
            parsed.version,
            pointer_path.display()
        )));
    }
    if parsed.papers_dir.is_empty() {
        return Err(CoreError::Io(format!(
            "the file recording your papers folder names no folder ({})",
            pointer_path.display()
        )));
    }
    Ok(Some(PathBuf::from(parsed.papers_dir)))
}

pub fn write(pointer_path: &Path, papers_dir: &Path) -> Result<(), CoreError> {
    let document = PointerFile {
        version: VERSION,
        papers_dir: papers_dir.to_string_lossy().into_owned(),
    };
    let bytes = serde_json::to_vec_pretty(&document).map_err(|e| CoreError::Io(e.to_string()))?;
    super::fs::atomic_write(pointer_path, &bytes)
}
