//! What can be said about a folder before the user commits to it.

use super::cloud_sync::{self, SyncEnvironment};
use super::fs::canonical_ish;
use serde::Serialize;
use std::path::Path;

/// Windows' classic path limit, against which the longest paper filename is checked.
pub const WINDOWS_MAX_PATH: usize = 260;
const LONGEST_PAPER_FILENAME_LEN: usize = "local-".len() + 64 + ".pdf".len() + ".part".len();

#[derive(Debug, Clone, Serialize)]
pub struct FolderInspection {
    pub papers_dir: String,
    /// `false` means the app could not use this folder at all and `problem` says why.
    pub usable: bool,
    pub problem: Option<String>,
    pub warnings: Vec<String>,
}

fn probe_writable(papers_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(papers_dir)
        .map_err(|e| format!("this folder could not be created: {e}"))?;
    let probe = papers_dir.join(".underscore-write-probe");
    let body = b"underscore write probe";
    std::fs::write(&probe, body).map_err(|e| format!("this folder cannot be written to: {e}"))?;
    let read_back =
        std::fs::read(&probe).map_err(|e| format!("this folder cannot be read back from: {e}"))?;
    let _ = std::fs::remove_file(&probe);
    if read_back != body {
        return Err("a test file written into this folder read back as something else".to_owned());
    }
    Ok(())
}

fn nesting_problem(papers_dir: &Path, current: Option<&Path>) -> Option<String> {
    let current = current?;
    let target = canonical_ish(papers_dir);
    let source = canonical_ish(current);
    if target == source {
        return Some("This is already your papers folder.".to_owned());
    }
    if target.starts_with(&source) {
        return Some(format!(
            "This folder is inside your current papers folder ({}), so moving into it would move \
             your library into itself. Choose a folder outside it.",
            source.display()
        ));
    }
    if source.starts_with(&target) {
        return Some(format!(
            "Your current papers folder ({}) is inside this one, so moving into it would move your \
             library into its own parent. Choose a different folder.",
            source.display()
        ));
    }
    None
}

pub fn inspect(
    papers_dir: &Path,
    current: Option<&Path>,
    environment: &SyncEnvironment,
) -> FolderInspection {
    let rendered = papers_dir.to_string_lossy().into_owned();
    let refused = |problem: String| FolderInspection {
        papers_dir: rendered.clone(),
        usable: false,
        problem: Some(problem),
        warnings: Vec::new(),
    };
    if let Some(problem) = nesting_problem(papers_dir, current) {
        return refused(problem);
    }
    if let Err(problem) = probe_writable(papers_dir) {
        return refused(problem);
    }
    let mut warnings = Vec::new();
    if let Some(warning) = cloud_sync::detect(papers_dir, environment) {
        warnings.push(warning);
    }
    if cfg!(windows)
        && papers_dir.to_string_lossy().chars().count() + 1 + LONGEST_PAPER_FILENAME_LEN
            > WINDOWS_MAX_PATH
    {
        warnings.push(format!(
            "This folder's path is long enough that some paper filenames would exceed Windows' \
             {WINDOWS_MAX_PATH}-character path limit. A shorter path is safer."
        ));
    }
    FolderInspection {
        papers_dir: rendered,
        usable: true,
        problem: None,
        warnings,
    }
}
