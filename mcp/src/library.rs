//! The library of the app as it is at the moment of one call.

use underscore_core::credentials::CredentialBackend;
use underscore_core::mcp::Mcp;
use underscore_core::ocr::offered_models;
use underscore_core::papers::PaperIdentity;
use underscore_core::projects::Project;
use underscore_core::{paper_key, Config, Core, CoreError, Models};
use serde::Deserialize;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct AppConfig {
    identifier: String,
}

/// Brings models onto this PC, and writes for each whole percent a line with its name and that.
pub async fn fetch_models(names: impl Iterator<Item = String>) -> Result<(), String> {
    let models = Models::new(&config(CredentialBackend::Memory)?);
    for name in names {
        let told = Cell::new(None);
        let tell = |here: u64, bytes: u64| {
            let percent = here * 100 / bytes.max(1);
            if told.replace(Some(percent)) != Some(percent) {
                println!("{name} {percent}");
            }
        };
        models.fetch(&name, tell).await.map_err(explain)?;
    }
    Ok(())
}

/// Writes for NSIS what the installer says of the models it offers.
pub async fn describe_models(file: &str) -> Result<(), String> {
    let mut text = String::new();
    for model in offered_models().await.map_err(explain)? {
        let key = model.key.to_uppercase();
        for (about, value) in [
            ("NAME", &model.name),
            ("LICENSE", &model.license),
            ("MB", &((model.bytes + 500_000) / 1_000_000).to_string()),
            ("KB", &model.bytes.div_ceil(1024).to_string()),
        ] {
            // NSIS runs what it reads, in a build that holds the key of the updates.
            let is_plain = |c: char| c.is_ascii_alphanumeric() || " .-_".contains(c);
            if !value.chars().all(is_plain) {
                return Err(format!("{value:?} is no plain {about} of a model"));
            }
            text += &format!("!define MODEL_{key}_{about} \"{value}\"\n");
        }
    }
    if let Some(dir) = Path::new(file).parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(file, text).map_err(|e| format!("{file}: {e}"))
}

/// Whether AI apps may use the library, and what they did.
pub fn desk() -> Result<Mcp, String> {
    let config = config(CredentialBackend::Memory)?;
    Ok(Mcp::new(&config.app_config_dir))
}

fn config(credentials: CredentialBackend) -> Result<Config, String> {
    let app: AppConfig =
        serde_json::from_str(include_str!("../../client/src-tauri/tauri.conf.json"))
            .map_err(|e| e.to_string())?;
    Ok(Config {
        app_config_dir: Config::default_config_dir(&app.identifier)
            .ok_or("this account has no folder for settings")?,
        papers_dir_override: None,
        credentials,
        semantic_scholar_url: None,
        bundled_dir: std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf)),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
    })
}

pub fn explain(error: CoreError) -> String {
    match error {
        CoreError::NoLibrary => {
            format!("{error}. The user has to open Underscore and choose one first.")
        }
        // The message SQLite has for its code 5.
        CoreError::Store(reason) if reason.contains("database is locked") => {
            "Another program is writing to the library, probably Underscore. Try again.".to_owned()
        }
        other => other.to_string(),
    }
}

tokio::task_local! {
    /// The library that a call has opened to change it, whose changes are recorded.
    pub static CHANGED: RefCell<Option<Core>>;
}

/// Opened for each call: the user can choose another folder at any time, and a file that stays
/// open here would keep the app on Windows from moving the library.
pub async fn open(writable: bool) -> Result<Core, String> {
    // The keys of the user stay out of reach.
    let core = attach(CredentialBackend::Memory, writable).await?;
    if writable && CHANGED.try_with(|_| ()).is_ok() {
        core.record().await.map_err(explain)?;
        CHANGED.with(|changed| changed.replace(Some(core.clone())));
    }
    Ok(core)
}

/// Reads what is left of the papers when there is no viewer that does it.
pub async fn read_papers() -> Result<(), String> {
    if !config(CredentialBackend::Memory)?.is_headless() {
        return Ok(());
    }
    let desk = desk()?;
    let is_on = || desk.choice().is_ok_and(|choice| choice.is_on);
    if !is_on() {
        return Ok(());
    }
    let core = open(true).await?;
    let read = core.background().run_without_app(is_on).await;
    read.map_err(explain)
}

/// With the keys of the user, for a tool that asks OpenAlex.
pub async fn open_online() -> Result<Core, String> {
    attach(CredentialBackend::Keyring, true).await
}

async fn attach(credentials: CredentialBackend, writable: bool) -> Result<Core, String> {
    // Loading one takes longer than answering a question with it.
    static MODELS: OnceLock<Models> = OnceLock::new();
    let config = config(credentials)?;
    let models = MODELS.get_or_init(|| Models::new(&config));
    Core::attach(config, writable, models)
        .await
        .map_err(explain)
}

/// The key of a paper whose PDF is there: the given one, or else the active tab's.
pub async fn held(core: &Core, paper: Option<String>) -> Result<String, String> {
    let key = match paper {
        Some(key) => key,
        None => active(core).await?.ok_or(
            "No tab is active in the project used last. Name a paper, get_library lists them.",
        )?,
    };
    paper_key::require_valid(&key).map_err(explain)?;
    if core.papers().is_held(&key).map_err(explain)? {
        return Ok(key);
    }
    let known = match identity(core, &key).await? {
        Some(known) => format!(
            "{} ({}{})",
            known.title.as_deref().unwrap_or("Title not known"),
            if known.authors.is_empty() {
                "authors not known".to_owned()
            } else {
                known.authors.join(", ")
            },
            known.year.map_or(String::new(), |year| format!(", {year}")),
        ),
        None => "Nothing is known about it".to_owned(),
    };
    Err(format!(
        "Underscore does not hold the PDF of {key}: {known}. It cannot be read \
         before fetch_paper has downloaded it or the user has opened it in Underscore."
    ))
}

/// The project used last.
pub async fn active_project(core: &Core) -> Result<Option<Project>, String> {
    Ok(core.projects().recent(1).await.map_err(explain)?.pop())
}

async fn active(core: &Core) -> Result<Option<String>, String> {
    let Some(project) = active_project(core).await? else {
        return Ok(None);
    };
    let tabs = core.projects().tabs(&project.id).await.map_err(explain)?;
    Ok(tabs
        .into_iter()
        .find(|tab| tab.is_active)
        .map(|tab| tab.paper_key))
}

async fn identity(core: &Core, key: &str) -> Result<Option<PaperIdentity>, String> {
    if let Some(paper) = core.papers().get(key).await.map_err(explain)? {
        return Ok(Some(paper.identity));
    }
    let listed = core.references().about(key).await.map_err(explain)?;
    Ok(listed.map(|reference| PaperIdentity {
        title: Some(reference.title),
        authors: reference.authors.into_iter().map(|a| a.name).collect(),
        year: reference.year,
        doi: reference.doi,
        arxiv_id: None,
        venue: reference.venue,
    }))
}
