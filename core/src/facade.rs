use crate::credentials::{CredentialBackend, CredentialStore};
use crate::error::CoreError;
use crate::find::SearchedPaper;
use crate::papers::cloud_sync::SyncEnvironment;
use crate::papers::inspect::FolderInspection;
use crate::papers::keys::Keys;
use crate::papers::{cloud_sync, inspect, mover, pointer, Layout};
use crate::pdf::unfinished::Unfinished;
use crate::pdf::Pictures;
use crate::store::Store;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Config {
    /// The per-user config directory: holds the pointer to the papers folder and the
    /// journal of an unfinished folder move. A Tauri client passes its app config dir.
    pub app_config_dir: PathBuf,
    /// A development seam: use this papers folder instead of the pointer's.
    pub papers_dir_override: Option<PathBuf>,
    pub credentials: CredentialBackend,
    /// A development seam: ask this address instead of Semantic Scholar's.
    pub semantic_scholar_url: Option<String>,
    /// The folder of the libraries and the OCR model that the client ships (its resource dir).
    pub bundled_dir: Option<PathBuf>,
    pub app_version: String,
}

/// Put beside the programs by an installation without the viewer.
const HEADLESS_FILE: &str = "headless";

impl Config {
    /// Whether only the MCP server is installed, without the viewer.
    pub fn is_headless(&self) -> bool {
        let folder = self.bundled_dir.as_ref();
        folder.is_some_and(|folder| folder.join(HEADLESS_FILE).is_file())
    }

    pub fn default_config_dir(bundle_identifier: &str) -> Option<PathBuf> {
        dirs::config_dir().map(|dir| dir.join(bundle_identifier))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Location {
    Ready {
        papers_dir: String,
    },
    /// First run: no folder has been chosen. Every library call fails with `NoLibrary`.
    NeedsFolder,
    MoveInterrupted {
        target: String,
        reason: String,
        can_abandon: bool,
    },
    Fault {
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct FolderChoice {
    pub papers_dir: String,
    pub moved_files: usize,
}

pub(crate) struct Library {
    pub layout: Layout,
    pub store: Store,
    pub keys: Arc<tokio::sync::RwLock<Keys>>,
}

struct Inner {
    config: Config,
    credentials: Box<dyn CredentialStore>,
    sync_env: SyncEnvironment,
    library: RwLock<Option<Arc<Library>>>,
    location: RwLock<Location>,
    openalex_gate: crate::openalex::budget::BudgetGate,
    downloading: Mutex<HashSet<String>>,
    resolving: tokio::sync::Mutex<()>,
    reading: tokio::sync::Mutex<()>,
    extracting: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    identifying: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    searched: Mutex<SearchedPaper>,
    pictures: Mutex<Pictures>,
    ocr: Arc<crate::ocr::Machine>,
    background: Arc<crate::background::Queue>,
    notion: crate::notion::Memory,
}

/// The models that papers are read with, and which papers were read. For a program that opens the
/// library again and again: a model stays in memory for a while after it was used, for every
/// [`Core`] that has the same ones.
pub struct Models {
    machine: Arc<crate::ocr::Machine>,
    background: Arc<crate::background::Queue>,
}

impl Models {
    /// For a program beside the app, whose memory the user does not see: a model leaves it soon
    /// after it was used.
    pub fn new(config: &Config) -> Models {
        Models::that_stay(config, Some(Duration::from_secs(20)))
    }

    fn that_stay(config: &Config, stays: Option<Duration>) -> Models {
        let shipped = config.bundled_dir.clone();
        let machine = crate::ocr::Machine::new(shipped, &config.app_config_dir, stays);
        Models {
            machine: Arc::new(machine),
            background: Default::default(),
        }
    }

    /// Brings a model onto this machine, which needs no library: `small`, `korean`, `formulas`,
    /// `meanings` or `translation`. Tells how many bytes of how many are here.
    pub async fn fetch(&self, name: &str, tell: impl Fn(u64, u64)) -> Result<(), CoreError> {
        self.machine.fetch_named(name, tell).await
    }
}

#[derive(Clone)]
pub struct Core {
    inner: Arc<Inner>,
}

impl Core {
    /// Starts the core: finishes an interrupted folder move if one is journaled, then opens
    /// the library the pointer names. Never fails; the outcome is in [`Core::location`].
    pub async fn start(config: Config) -> Core {
        let core = Core::new(config);
        core.resolve_at_start().await;
        core
    }

    /// Opens the library the app has set up, for another program that works beside the app.
    /// Creates no folder and no database, and neither continues nor accepts a folder move that is
    /// under way. Without `writable` every write to the database fails.
    pub async fn attach(
        config: Config,
        writable: bool,
        models: &Models,
    ) -> Result<Core, CoreError> {
        let core = Core::with_models(config, models);
        if mover::read_journal(&core.journal_path())?.is_some() {
            return Err(CoreError::Io(
                "Underscore is moving its papers folder, or that move was interrupted. Open \
                 Underscore and let the move finish first"
                    .to_owned(),
            ));
        }
        let papers_dir = core.chosen_folder()?.ok_or(CoreError::NoLibrary)?;
        let layout = Layout::new(&papers_dir);
        if !layout.store_file().is_file() {
            return Err(CoreError::Io(format!(
                "there is no Underscore library at {}. The folder is missing, not connected or was \
                 moved. Open Underscore to see what is wrong",
                papers_dir.display()
            )));
        }
        let store = Store::attach(&layout.store_file(), writable).await?;
        core.background_queue().serve(&papers_dir);
        core.set_opened(layout, store);
        Ok(core)
    }

    fn new(config: Config) -> Core {
        let models = Models::that_stay(&config, None);
        Core::with_models(config, &models)
    }

    fn with_models(config: Config, models: &Models) -> Core {
        crate::pdf::engine::configure(config.bundled_dir.clone());
        let unfinished = Unfinished {
            app_config_dir: &config.app_config_dir,
        };
        // Without a folder for settings nothing can be remembered.
        let _ = unfinished.look();
        let credentials = config.credentials.open();
        Core {
            inner: Arc::new(Inner {
                credentials,
                sync_env: SyncEnvironment::from_host(),
                library: RwLock::new(None),
                location: RwLock::new(Location::NeedsFolder),
                openalex_gate: Default::default(),
                downloading: Default::default(),
                resolving: Default::default(),
                reading: Default::default(),
                extracting: Default::default(),
                identifying: Default::default(),
                searched: Default::default(),
                pictures: Default::default(),
                background: models.background.clone(),
                notion: Default::default(),
                ocr: models.machine.clone(),
                config,
            }),
        }
    }

    pub(crate) fn notion_memory(&self) -> &crate::notion::Memory {
        &self.inner.notion
    }

    pub fn app_version(&self) -> &str {
        &self.inner.config.app_version
    }

    pub fn config(&self) -> &Config {
        &self.inner.config
    }

    pub(crate) fn unfinished(&self) -> Unfinished<'_> {
        Unfinished {
            app_config_dir: &self.inner.config.app_config_dir,
        }
    }

    /// Whether reading the paper once ended the program, and the user has not opened it since.
    pub(crate) async fn is_unfinished(&self, paper_key: &str) -> Result<bool, CoreError> {
        let library = self.library()?;
        let path = library
            .layout
            .require_held(library.keys.read().await.now(paper_key));
        Ok(path.is_ok_and(|path| self.unfinished().papers().contains(&path)))
    }

    pub(crate) fn credential_store(&self) -> &dyn CredentialStore {
        self.inner.credentials.as_ref()
    }

    pub(crate) fn openalex_gate(&self) -> &crate::openalex::budget::BudgetGate {
        &self.inner.openalex_gate
    }

    /// The papers a PDF is being fetched for right now.
    pub(crate) fn downloading(&self) -> MutexGuard<'_, HashSet<String>> {
        self.inner
            .downloading
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    }

    /// Held while a bibliography is resolved, so that two readers of a paper do not both ask.
    pub(crate) fn resolving(&self) -> &tokio::sync::Mutex<()> {
        &self.inner.resolving
    }

    /// Held while the texts of the papers are read, which is done once for each.
    pub(crate) fn reading(&self) -> &tokio::sync::Mutex<()> {
        &self.inner.reading
    }

    /// Held while a paper is read for the first time, so that two who ask for it read it once and
    /// its file stays where it is.
    pub(crate) fn extracting(&self, paper_key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let papers = self.inner.extracting.lock();
        let mut papers = papers.unwrap_or_else(|p| p.into_inner());
        papers.entry(paper_key.to_owned()).or_default().clone()
    }

    /// Held while it is asked which work a paper is.
    pub(crate) fn identifying(&self, paper_key: &str) -> Arc<tokio::sync::Mutex<()>> {
        let papers = self.inner.identifying.lock();
        let mut papers = papers.unwrap_or_else(|p| p.into_inner());
        papers.entry(paper_key.to_owned()).or_default().clone()
    }

    pub(crate) fn pictures(&self) -> MutexGuard<'_, Pictures> {
        self.inner
            .pictures
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    }

    pub(crate) fn ocr_machine(&self) -> &Arc<crate::ocr::Machine> {
        &self.inner.ocr
    }

    pub(crate) fn background_queue(&self) -> &crate::background::Queue {
        &self.inner.background
    }

    pub(crate) fn searched(&self) -> std::sync::MutexGuard<'_, SearchedPaper> {
        self.inner
            .searched
            .lock()
            .unwrap_or_else(|p| p.into_inner())
    }

    pub fn location(&self) -> Location {
        self.inner
            .location
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    fn set_location(&self, location: Location) {
        *self
            .inner
            .location
            .write()
            .unwrap_or_else(|p| p.into_inner()) = location;
    }

    /// The folder of the library that is open.
    pub fn papers_dir(&self) -> Result<PathBuf, CoreError> {
        Ok(self.library()?.layout.papers_dir().to_owned())
    }

    pub(crate) fn library(&self) -> Result<Arc<Library>, CoreError> {
        self.inner
            .library
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
            .ok_or(CoreError::NoLibrary)
    }

    fn library_opt(&self) -> Option<Arc<Library>> {
        self.inner
            .library
            .read()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    fn set_library(&self, library: Option<Arc<Library>>) {
        *self
            .inner
            .library
            .write()
            .unwrap_or_else(|p| p.into_inner()) = library;
    }

    fn pointer_path(&self) -> PathBuf {
        pointer::pointer_path(&self.inner.config.app_config_dir)
    }

    fn journal_path(&self) -> PathBuf {
        mover::journal_path(&self.inner.config.app_config_dir)
    }

    fn chosen_folder(&self) -> Result<Option<PathBuf>, CoreError> {
        match &self.inner.config.papers_dir_override {
            Some(dir) => Ok(Some(dir.clone())),
            None => pointer::read(&self.pointer_path()),
        }
    }

    async fn resolve_at_start(&self) {
        let journal = self.journal_path();
        match mover::read_journal(&journal) {
            Err(e) => {
                self.set_location(Location::Fault {
                    reason: e.to_string(),
                });
                return;
            }
            Ok(Some(recorded)) => {
                if !self.finish_move(&journal, &recorded.target).await {
                    return;
                }
            }
            Ok(None) => {}
        }
        let chosen = match self.chosen_folder() {
            Ok(dir) => dir,
            Err(e) => {
                self.set_location(Location::Fault {
                    reason: e.to_string(),
                });
                return;
            }
        };
        match chosen {
            Some(dir) => {
                if let Err(e) = self.open_library(&dir).await {
                    self.set_location(Location::Fault {
                        reason: format!("your papers folder could not be opened: {e}"),
                    });
                }
            }
            None => self.set_location(Location::NeedsFolder),
        }
    }

    async fn open_library(&self, papers_dir: &Path) -> Result<(), CoreError> {
        let layout = Layout::new(papers_dir);
        layout.prepare()?;
        let store = Store::open(&layout.store_file()).await?;
        self.set_opened(layout, store);
        self.background_queue().restart();
        Ok(())
    }

    fn set_opened(&self, layout: Layout, store: Store) {
        let papers_dir = layout.papers_dir().to_string_lossy().into_owned();
        self.set_library(Some(Arc::new(Library {
            layout,
            store,
            keys: Default::default(),
        })));
        self.set_location(Location::Ready { papers_dir });
    }

    async fn finish_move(&self, journal: &Path, target: &str) -> bool {
        let journal_owned = journal.to_path_buf();
        let outcome = tokio::task::spawn_blocking(move || mover::run(&journal_owned))
            .await
            .unwrap_or_else(|e| Err(CoreError::Io(format!("the move task failed: {e}"))));
        match outcome {
            Ok(moved_to) => {
                let pointed = pointer::write(&self.pointer_path(), &moved_to);
                if let Err(e) = pointed.and_then(|()| mover::finish(journal)) {
                    self.set_location(Location::Fault {
                        reason: e.to_string(),
                    });
                    return false;
                }
                if let Err(e) = self.open_library(&moved_to).await {
                    self.set_location(Location::Fault {
                        reason: format!("your papers folder could not be opened: {e}"),
                    });
                    return false;
                }
                true
            }
            Err(e) => {
                self.set_library(None);
                self.set_location(Location::MoveInterrupted {
                    target: target.to_owned(),
                    reason: e.to_string(),
                    can_abandon: mover::can_abandon(journal).unwrap_or(false),
                });
                false
            }
        }
    }

    /// A folder of its own among those of the user, which need not be there yet. None when all that
    /// come into question are synchronized.
    pub fn suggested_folder(&self) -> Option<PathBuf> {
        let parents = [dirs::document_dir(), dirs::home_dir()];
        let mut folders = parents
            .into_iter()
            .flatten()
            .map(|dir| dir.join("Underscore"));
        folders.find(|dir| cloud_sync::detect(dir, &self.inner.sync_env).is_none())
    }

    pub fn inspect_folder(&self, path: &Path) -> FolderInspection {
        let current = self.library_opt();
        inspect::inspect(
            path,
            current.as_ref().map(|l| l.layout.papers_dir()),
            &self.inner.sync_env,
        )
    }

    /// Chooses the papers folder. On first run this opens the library there; with a library
    /// already open it moves every paper and the database into the new folder first.
    pub async fn choose_papers_folder(&self, path: &Path) -> Result<FolderChoice, CoreError> {
        let inspection = self.inspect_folder(path);
        if !inspection.usable {
            return Err(CoreError::InvalidInput(
                inspection
                    .problem
                    .unwrap_or_else(|| "this folder cannot be used".to_owned()),
            ));
        }
        let Some(current) = self.library_opt() else {
            self.open_library(path).await?;
            pointer::write(&self.pointer_path(), path)?;
            return Ok(FolderChoice {
                papers_dir: path.to_string_lossy().into_owned(),
                moved_files: 0,
            });
        };
        let journal = self.journal_path();
        let source = current.layout.papers_dir().to_path_buf();
        let pairs = mover::begin(&journal, &source, path)?;
        current.store.close().await;
        self.set_library(None);
        if self.finish_move(&journal, &path.to_string_lossy()).await {
            Ok(FolderChoice {
                papers_dir: path.to_string_lossy().into_owned(),
                moved_files: pairs.len(),
            })
        } else {
            Err(CoreError::Io(match self.location() {
                Location::MoveInterrupted { reason, .. } | Location::Fault { reason } => reason,
                _ => "the library move did not complete".to_owned(),
            }))
        }
    }

    /// Opens the papers folder again, for when what [`Location::Fault`] named is dealt with.
    pub async fn reopen_papers_folder(&self) -> Location {
        self.resolve_at_start().await;
        self.location()
    }

    pub async fn resume_papers_move(&self) -> Result<Location, CoreError> {
        let journal = self.journal_path();
        let recorded = mover::read_journal(&journal)?.ok_or_else(|| {
            CoreError::InvalidInput("there is no unfinished library move".to_owned())
        })?;
        self.finish_move(&journal, &recorded.target).await;
        Ok(self.location())
    }

    /// Gives up an interrupted move while nothing has landed at the target, and reopens the
    /// library where it was.
    pub async fn abandon_papers_move(&self) -> Result<Location, CoreError> {
        let journal = self.journal_path();
        let source = mover::abandon(&journal)?;
        self.open_library(&source).await?;
        pointer::write(&self.pointer_path(), &source)?;
        Ok(self.location())
    }
}
