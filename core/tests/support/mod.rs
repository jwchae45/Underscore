#![allow(dead_code)]

use underscore_core::credentials::CredentialBackend;
use underscore_core::{Config, Core, Location};
use std::path::{Path, PathBuf};

pub fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .to_path_buf()
}

pub fn paper(name: &str) -> PathBuf {
    let path = repo_root().join("ref").join("papers").join(name);
    assert!(path.is_file(), "missing fixture {}", path.display());
    path
}

/// A core over a fresh config dir, with credentials in memory and PDFium from the host.
pub fn config(config_dir: &Path) -> Config {
    Config {
        app_config_dir: config_dir.to_path_buf(),
        papers_dir_override: None,
        credentials: CredentialBackend::File {
            path: config_dir.join("credentials.json"),
        },
        semantic_scholar_url: None,
        bundled_dir: None,
        app_version: "test".to_owned(),
    }
}

pub async fn start(config_dir: &Path) -> Core {
    Core::start(config(config_dir)).await
}

pub fn papers_dir_of(core: &Core) -> PathBuf {
    match core.location() {
        Location::Ready { papers_dir } => PathBuf::from(papers_dir),
        other => panic!("library not ready: {other:?}"),
    }
}
