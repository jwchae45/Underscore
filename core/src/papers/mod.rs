//! The papers folder: every paper as `{key}.pdf`, plus `.underscore/` for the database and logs.

pub mod cloud_sync;
pub(crate) mod fs;
pub mod handle;
pub mod inspect;
pub(crate) mod keys;
pub mod mover;
pub mod pointer;

use crate::error::{io_at, CoreError};
use std::path::{Path, PathBuf};

pub const UNDERSCORE_DIR: &str = ".underscore";
pub const STORE_FILE: &str = "underscore.db";
pub const LOGS_DIR: &str = "logs";
pub const PDF_EXTENSION: &str = "pdf";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    papers_dir: PathBuf,
}

impl Layout {
    pub fn new(papers_dir: impl Into<PathBuf>) -> Layout {
        Layout {
            papers_dir: papers_dir.into(),
        }
    }

    pub fn papers_dir(&self) -> &Path {
        &self.papers_dir
    }

    pub fn underscore_dir(&self) -> PathBuf {
        self.papers_dir.join(UNDERSCORE_DIR)
    }

    pub fn store_file(&self) -> PathBuf {
        self.underscore_dir().join(STORE_FILE)
    }

    pub fn vocabulary_file(&self) -> PathBuf {
        self.underscore_dir().join("vocabulary.txt")
    }

    pub fn vocabulary_link_file(&self) -> PathBuf {
        self.underscore_dir().join("vocabulary-link.txt")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.underscore_dir().join(LOGS_DIR)
    }

    pub fn pdf_path(&self, paper_key: &str) -> PathBuf {
        self.papers_dir.join(format!("{paper_key}.{PDF_EXTENSION}"))
    }

    pub fn is_held(&self, paper_key: &str) -> bool {
        self.pdf_path(paper_key).is_file()
    }

    pub fn require_held(&self, paper_key: &str) -> Result<PathBuf, CoreError> {
        let path = self.pdf_path(paper_key);
        if path.is_file() {
            Ok(path)
        } else {
            Err(CoreError::NotHeld(paper_key.to_owned()))
        }
    }

    pub fn prepare(&self) -> Result<(), CoreError> {
        std::fs::create_dir_all(&self.papers_dir).map_err(|e| io_at(&self.papers_dir, e))?;
        let underscore = self.underscore_dir();
        std::fs::create_dir_all(&underscore).map_err(|e| io_at(&underscore, e))?;
        let logs = self.logs_dir();
        std::fs::create_dir_all(&logs).map_err(|e| io_at(&logs, e))?;
        Ok(())
    }

    /// Writes `bytes` as `{key}.pdf` through a partial file and a rename, so a reader never
    /// sees a half-written paper.
    pub fn write_pdf(&self, paper_key: &str, bytes: &[u8]) -> Result<PathBuf, CoreError> {
        let path = self.pdf_path(paper_key);
        fs::atomic_write(&path, bytes)?;
        Ok(path)
    }

    pub fn import_pdf(&self, paper_key: &str, source: &Path) -> Result<PathBuf, CoreError> {
        let destination = self.pdf_path(paper_key);
        if fs::same_file(source, &destination) {
            return Ok(destination);
        }
        fs::link_or_copy(source, &destination)?;
        Ok(destination)
    }

    /// Fails when the folder cannot be read through, which is not the same as an empty one.
    pub fn held_keys(&self) -> Result<Vec<String>, CoreError> {
        let entries = std::fs::read_dir(&self.papers_dir).and_then(Iterator::collect);
        let entries: Vec<std::fs::DirEntry> = entries.map_err(|e| io_at(&self.papers_dir, e))?;
        let mut keys: Vec<String> = entries
            .into_iter()
            .filter(|entry| entry.path().is_file())
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let stem = name.strip_suffix(&format!(".{PDF_EXTENSION}"))?.to_owned();
                crate::paper_key::is_valid(&stem).then_some(stem)
            })
            .collect();
        keys.sort();
        Ok(keys)
    }
}

pub use handle::{ImportedPaper, LocalPaper, PaperIdentity, PaperView, Papers};
