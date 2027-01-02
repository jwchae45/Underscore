//! Remembers the papers whose reading ended the program, so that it is not ended by them at every
//! start.

use crate::error::{io_at, CoreError};
use crate::papers::fs::atomic_write;
use std::fs::File;
use std::io::{Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Has a file for each running program, with the papers it is reading right now.
const READING_DIR: &str = "reading";
/// Held while one program looks at the files of the others.
const LOOKING_FILE: &str = "reading.lock";
const UNFINISHED_FILE: &str = "unfinished.json";

static NOW: OnceLock<Option<Mutex<Now>>> = OnceLock::new();

struct Now {
    /// Stays locked until the system ends the program.
    file: File,
    papers: Vec<PathBuf>,
    is_leaving: bool,
}

impl Now {
    /// Is not synced: what was written outlives the program, and a power failure is not the fault
    /// of a paper.
    fn write(&mut self) {
        let text = serde_json::to_vec(&self.papers).unwrap_or_default();
        let _ = self
            .file
            .rewind()
            .and_then(|()| self.file.write_all(&text))
            .and_then(|()| self.file.set_len(text.len() as u64));
    }
}

fn now() -> Option<MutexGuard<'static, Now>> {
    let now = NOW.get()?.as_ref()?;
    Some(now.lock().unwrap_or_else(|p| p.into_inner()))
}

/// Reads a paper, and remembers it for as long as `read` has not returned. An exception of PDFium
/// drops what is on the stack before it ends the program, so a guard would forget the paper.
pub(crate) fn reading<T>(path: &Path, read: impl FnOnce() -> T) -> T {
    if let Some(mut now) = now().filter(|now| !now.is_leaving) {
        now.papers.push(path.to_owned());
        now.write();
    }
    let read = read();
    if let Some(mut now) = now().filter(|now| !now.is_leaving) {
        if let Some(at) = now.papers.iter().position(|paper| paper == path) {
            now.papers.swap_remove(at);
            now.write();
        }
    }
    read
}

/// To be called before the program is ended on purpose, which does not wait for what is being read.
pub fn leave() {
    if let Some(mut now) = now() {
        now.papers.clear();
        now.write();
        now.is_leaving = true;
    }
}

/// The papers of one folder of settings that are left alone until the user opens them.
pub(crate) struct Unfinished<'a> {
    pub app_config_dir: &'a Path,
}

impl Unfinished<'_> {
    /// Learns what the programs that were ended since were reading.
    pub fn look(&self) -> Result<(), CoreError> {
        let _alone = self.alone()?;
        let dir = self.app_config_dir.join(READING_DIR);
        std::fs::create_dir_all(&dir).map_err(|e| io_at(&dir, e))?;
        let mut papers = self.papers();
        let known = papers.len();
        let mut left = Vec::new();
        for entry in std::fs::read_dir(&dir).map_err(|e| io_at(&dir, e))? {
            let path = entry?.path();
            let is_running = File::open(&path).map_or(true, |file| file.try_lock_shared().is_err());
            if is_running {
                continue;
            }
            let text = std::fs::read(&path).unwrap_or_default();
            let read: Vec<PathBuf> = serde_json::from_slice(&text).unwrap_or_default();
            for paper in read {
                if !papers.contains(&paper) {
                    papers.push(paper);
                }
            }
            left.push(path);
        }
        if papers.len() > known {
            self.write(&papers)?;
        }
        for path in left {
            let _ = std::fs::remove_file(path);
        }
        NOW.get_or_init(|| {
            let file = File::create(dir.join(format!("{}.json", std::process::id()))).ok()?;
            file.try_lock().ok()?;
            Some(Mutex::new(Now {
                file,
                papers: Vec::new(),
                is_leaving: false,
            }))
        });
        Ok(())
    }

    pub fn papers(&self) -> Vec<PathBuf> {
        let text = std::fs::read(self.app_config_dir.join(UNFINISHED_FILE)).unwrap_or_default();
        serde_json::from_slice(&text).unwrap_or_default()
    }

    /// For a paper that the user opens.
    pub fn forget(&self, path: &Path) -> Result<(), CoreError> {
        if !self.papers().iter().any(|paper| paper == path) {
            return Ok(());
        }
        let _alone = self.alone()?;
        let mut papers = self.papers();
        papers.retain(|paper| paper != path);
        self.write(&papers)
    }

    fn write(&self, papers: &[PathBuf]) -> Result<(), CoreError> {
        let file = self.app_config_dir.join(UNFINISHED_FILE);
        atomic_write(&file, &serde_json::to_vec_pretty(papers)?)
    }

    fn alone(&self) -> Result<File, CoreError> {
        std::fs::create_dir_all(self.app_config_dir).map_err(|e| io_at(self.app_config_dir, e))?;
        let path = self.app_config_dir.join(LOOKING_FILE);
        let file = File::create(&path).map_err(|e| io_at(&path, e))?;
        file.lock().map_err(|e| io_at(&path, e))?;
        Ok(file)
    }
}
