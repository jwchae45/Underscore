//! Each file is copied to a `.part` sibling, verified by digest, renamed into place and only then
//! removed from the source, so an interruption leaves every file in exactly one folder.

use super::fs::{self, part_path};
use super::{Layout, UNDERSCORE_DIR};
use crate::error::{io_at, CoreError};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const JOURNAL_FILE: &str = "papers-move.json";
const VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveJournal {
    pub version: u32,
    pub source: String,
    pub target: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovePair {
    pub source: PathBuf,
    pub destination: PathBuf,
}

pub fn journal_path(app_config_dir: &Path) -> PathBuf {
    app_config_dir.join(JOURNAL_FILE)
}

fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            files_under(&path, out);
        } else if path.is_file() {
            out.push(path);
        }
    }
}

/// Every file that has to move: the PDFs at the root, then everything under `.underscore/`.
pub fn plan(source: &Path, target: &Path) -> Result<Vec<MovePair>, CoreError> {
    let source_layout = Layout::new(source);
    let mut pairs = Vec::new();
    for key in source_layout.held_keys()? {
        pairs.push(MovePair {
            source: source_layout.pdf_path(&key),
            destination: Layout::new(target).pdf_path(&key),
        });
    }
    let source_underscore = source_layout.underscore_dir();
    let mut files = Vec::new();
    files_under(&source_underscore, &mut files);
    for file in files {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.ends_with(".part") {
            continue;
        }
        let relative = file
            .strip_prefix(&source_underscore)
            .unwrap_or(&file)
            .to_path_buf();
        pairs.push(MovePair {
            source: file.clone(),
            destination: target.join(UNDERSCORE_DIR).join(relative),
        });
    }
    Ok(pairs)
}

/// Refuses before anything moves when the target already holds a different file at a
/// destination.
pub fn preflight(pairs: &[MovePair]) -> Result<(), CoreError> {
    for pair in pairs {
        if !pair.destination.exists() {
            continue;
        }
        if !fs::same_content(&pair.source, &pair.destination)? {
            return Err(CoreError::Io(format!(
                "the new folder already has a different file at {}. Nothing has been moved. Move or \
                 remove that file and try again.",
                pair.destination.display()
            )));
        }
    }
    Ok(())
}

pub fn read_journal(journal_path: &Path) -> Result<Option<MoveJournal>, CoreError> {
    let bytes = match std::fs::read(journal_path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(CoreError::Io(format!(
                "the record of an unfinished library move could not be read ({}): {e}",
                journal_path.display()
            )))
        }
    };
    let journal: MoveJournal = serde_json::from_slice(&bytes).map_err(|e| {
        CoreError::Io(format!(
            "the record of an unfinished library move is not readable as this app wrote it ({}): {e}",
            journal_path.display()
        ))
    })?;
    if journal.version != VERSION {
        return Err(CoreError::Io(format!(
            "the record of an unfinished library move is version {} and this app writes version {VERSION} ({}). \
             Remove that file and start the app again; your papers folder is untouched.",
            journal.version,
            journal_path.display()
        )));
    }
    Ok(Some(journal))
}

fn require_journal(journal_path: &Path) -> Result<MoveJournal, CoreError> {
    read_journal(journal_path)?.ok_or_else(|| {
        CoreError::Io(format!(
            "there is no record of a library move to run ({})",
            journal_path.display()
        ))
    })
}

/// Writes the journal. After this, `run` finishes the move however many times it takes.
pub fn begin(
    journal_path: &Path,
    source: &Path,
    target: &Path,
) -> Result<Vec<MovePair>, CoreError> {
    let pairs = plan(source, target)?;
    preflight(&pairs)?;
    Layout::new(target).prepare()?;
    let journal = MoveJournal {
        version: VERSION,
        source: source.to_string_lossy().into_owned(),
        target: target.to_string_lossy().into_owned(),
    };
    let bytes = serde_json::to_vec_pretty(&journal).map_err(|e| CoreError::Io(e.to_string()))?;
    fs::atomic_write(journal_path, &bytes)?;
    Ok(pairs)
}

/// Runs or resumes the journaled move. Returns the target folder. The journal stays until
/// [`finish`], so that the move is known of as long as the app still points to the source.
pub fn run(journal_path: &Path) -> Result<PathBuf, CoreError> {
    let journal = require_journal(journal_path)?;
    let source = PathBuf::from(&journal.source);
    let target = PathBuf::from(&journal.target);
    let pairs = plan(&source, &target)?;
    preflight(&pairs)?;
    Layout::new(&target).prepare()?;
    for pair in &pairs {
        move_one(pair)?;
    }
    Ok(target)
}

/// Removes the journal and the empty folders at the source, once the app points to the target.
pub fn finish(journal_path: &Path) -> Result<(), CoreError> {
    let journal = require_journal(journal_path)?;
    std::fs::remove_file(journal_path).map_err(|e| io_at(journal_path, e))?;
    if let Some(parent) = journal_path.parent() {
        fs::sync_dir(parent)?;
    }
    prune_empty(&Path::new(&journal.source).join(UNDERSCORE_DIR));
    Ok(())
}

fn move_one(pair: &MovePair) -> Result<(), CoreError> {
    if pair.destination.exists() {
        if pair.source.exists() {
            if !fs::same_content(&pair.source, &pair.destination)? {
                return Err(CoreError::Io(format!(
                    "{} already exists with different contents. Nothing further has been moved.",
                    pair.destination.display()
                )));
            }
            std::fs::remove_file(&pair.source).map_err(|e| io_at(&pair.source, e))?;
        }
        return Ok(());
    }
    if !pair.source.exists() {
        return Err(CoreError::Io(format!(
            "{} is no longer where the library move recorded it, and it has not arrived at {}. \
             Nothing further has been moved.",
            pair.source.display(),
            pair.destination.display()
        )));
    }
    fs::copy_atomic(&pair.source, &pair.destination)?;
    std::fs::remove_file(&pair.source).map_err(|e| io_at(&pair.source, e))?;
    Ok(())
}

fn prune_empty(dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if entry.path().is_dir() {
                prune_empty(&entry.path());
            }
        }
    }
    let _ = std::fs::remove_dir(dir);
}

fn landed_at_target(target: &Path) -> Result<usize, CoreError> {
    if !target.is_dir() {
        return Ok(0);
    }
    let layout = Layout::new(target);
    let mut files = Vec::new();
    files_under(&layout.underscore_dir(), &mut files);
    let others = files.iter().map(|file| file.to_string_lossy());
    let others = others.filter(|file| !file.ends_with(".part")).count();
    Ok(layout.held_keys()?.len() + others)
}

/// A move can be abandoned only while nothing has landed at the target, so abandoning
/// never splits a library across two folders.
pub fn can_abandon(journal_path: &Path) -> Result<bool, CoreError> {
    let journal = require_journal(journal_path)?;
    Ok(landed_at_target(Path::new(&journal.target))? == 0)
}

/// Removes the journal and any partial files. Returns the source folder, which is still
/// the library.
pub fn abandon(journal_path: &Path) -> Result<PathBuf, CoreError> {
    let journal = require_journal(journal_path)?;
    let target = PathBuf::from(&journal.target);
    let landed = landed_at_target(&target)?;
    if landed > 0 {
        return Err(CoreError::Io(format!(
            "{landed} file(s) are already at {}, so leaving the move unfinished would split your \
             library across two folders. Continue the move instead.",
            journal.target
        )));
    }
    for pair in plan(Path::new(&journal.source), &target)? {
        let part = part_path(&pair.destination);
        if part.exists() {
            let _ = std::fs::remove_file(&part);
        }
    }
    std::fs::remove_file(journal_path).map_err(|e| io_at(journal_path, e))?;
    Ok(PathBuf::from(journal.source))
}
