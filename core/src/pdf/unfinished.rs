//! Remembers the papers that ended the program that read them, so that they do not end it again and
//! again.

use crate::error::{io_at, CoreError};
use crate::papers::fs::atomic_write;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Held while the list is changed, by any program.
const LOCK_FILE: &str = "reading.lock";
const UNFINISHED_FILE: &str = "unfinished.json";

static APP_CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn configure(app_config_dir: &Path) {
    let _ = APP_CONFIG_DIR.set(app_config_dir.to_owned());
}

/// Without a folder for settings nothing can be remembered.
pub(super) fn add(path: &Path) {
    if let Some(app_config_dir) = APP_CONFIG_DIR.get() {
        let _ = Unfinished { app_config_dir }.add(path);
    }
}

pub(super) fn has(path: &Path) -> bool {
    APP_CONFIG_DIR.get().is_some_and(|app_config_dir| {
        let papers = Unfinished { app_config_dir }.papers();
        papers.iter().any(|paper| paper == path)
    })
}

/// The papers of one folder of settings that are left alone until the user opens them.
pub(crate) struct Unfinished<'a> {
    pub app_config_dir: &'a Path,
}

impl Unfinished<'_> {
    pub fn papers(&self) -> Vec<PathBuf> {
        let text = std::fs::read(self.app_config_dir.join(UNFINISHED_FILE)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    fn add(&self, path: &Path) -> Result<(), CoreError> {
        self.change(|papers| {
            if !papers.iter().any(|paper| paper == path) {
                papers.push(path.to_owned());
            }
        })
    }

    /// For a paper that the user opens.
    pub fn forget(&self, path: &Path) -> Result<(), CoreError> {
        if !self.papers().iter().any(|paper| paper == path) {
            return Ok(());
        }
        self.change(|papers| papers.retain(|paper| paper != path))
    }

    fn change(&self, change: impl FnOnce(&mut Vec<PathBuf>)) -> Result<(), CoreError> {
        std::fs::create_dir_all(self.app_config_dir).map_err(|e| io_at(self.app_config_dir, e))?;
        let path = self.app_config_dir.join(LOCK_FILE);
        let alone = File::create(&path).map_err(|e| io_at(&path, e))?;
        alone.lock().map_err(|e| io_at(&path, e))?;
        let mut papers = self.papers();
        change(&mut papers);
        let file = self.app_config_dir.join(UNFINISHED_FILE);
        atomic_write(&file, &serde_json::to_vec_pretty(&papers)?)
    }
}
