//! A live SQLite file under a sync client is a known corruption risk, so a papers folder there is
//! warned about, never blocked.

use std::path::{Path, PathBuf};

const SUSPECTED_SYNC_FOLDER_NAMES: &[&str] = &[
    "dropbox",
    "onedrive",
    "google drive",
    "googledrive",
    "my drive",
    "icloud drive",
    "icloud~",
    "mobile documents",
    "box",
    "box sync",
    "nextcloud",
    "owncloud",
    "mega",
    "megasync",
    "pcloud",
    "pclouddrive",
    "yandex.disk",
    "yandexdisk",
    "syncthing",
    "resilio sync",
    "sync.com",
];

/// What the host says about its sync clients: Dropbox's own `info.json` and OneDrive's
/// environment variables.
#[derive(Debug, Clone, Default)]
pub struct SyncEnvironment {
    pub dropbox_info_json: Option<String>,
    pub onedrive_roots: Vec<PathBuf>,
}

impl SyncEnvironment {
    pub fn from_host() -> Self {
        let mut dropbox_paths = Vec::new();
        if let Some(home) = dirs::home_dir() {
            dropbox_paths.push(home.join(".dropbox").join("info.json"));
        }
        for var in ["APPDATA", "LOCALAPPDATA"] {
            if let Ok(dir) = std::env::var(var) {
                dropbox_paths.push(PathBuf::from(dir).join("Dropbox").join("info.json"));
            }
        }
        SyncEnvironment {
            dropbox_info_json: dropbox_paths
                .into_iter()
                .find_map(|path| std::fs::read_to_string(path).ok()),
            onedrive_roots: ["OneDrive", "OneDriveCommercial", "OneDriveConsumer"]
                .into_iter()
                .filter_map(|name| std::env::var(name).ok())
                .filter(|value| !value.trim().is_empty())
                .map(PathBuf::from)
                .collect(),
        }
    }
}

fn dropbox_roots(info_json: &str) -> Vec<PathBuf> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(info_json) else {
        return Vec::new();
    };
    let Some(accounts) = value.as_object() else {
        return Vec::new();
    };
    accounts
        .values()
        .filter_map(|account| account.get("path"))
        .filter_map(|path| path.as_str())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect()
}

fn is_under(candidate: &Path, root: &Path) -> bool {
    candidate == root || candidate.starts_with(root)
}

pub fn detect(papers_dir: &Path, environment: &SyncEnvironment) -> Option<String> {
    let risk = "Databases kept live inside a sync folder are a known corruption risk, because \
                sync clients copy files while they are being written.";
    if let Some(info) = environment.dropbox_info_json.as_deref() {
        for root in dropbox_roots(info) {
            if is_under(papers_dir, &root) {
                return Some(format!(
                    "This folder is inside your Dropbox folder ({}). {risk} You can still choose it.",
                    root.display()
                ));
            }
        }
    }
    for root in &environment.onedrive_roots {
        if is_under(papers_dir, root) {
            return Some(format!(
                "This folder is inside a OneDrive folder ({}). {risk} You can still choose it.",
                root.display()
            ));
        }
    }
    for component in papers_dir.components() {
        let name = component.as_os_str().to_string_lossy().to_ascii_lowercase();
        if let Some(matched) = SUSPECTED_SYNC_FOLDER_NAMES.iter().find(|c| **c == name) {
            return Some(format!(
                "This folder's name looks like a sync folder (\"{matched}\" is in its path). {risk} \
                 You can still choose it."
            ));
        }
    }
    None
}
