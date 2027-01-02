//! Where the PDFs are kept: on this computer, in a database of the user in Notion, or in both.

mod api;

pub use api::NotionPage;

use crate::error::{io_at, CoreError, ErrorDto};
use crate::facade::Core;
use crate::paper_key;
use crate::projects::ProjectStatus;
use crate::secret::Secret;
use crate::util::{hex, now, sha256_file};
use crate::venues::short_name;
use api::Api;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::Row;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Instant;

const CONNECTION: &str = "notion";
const STORAGE: &str = "storage";
const WORKSPACES: &str = "notion_workspaces";
/// The most of a name or a title that Notion takes.
const LONGEST_TEXT: usize = 2000;
/// The same for an option and a file.
const LONGEST_NAME: usize = 100;
/// What Notion calls the states of a new status, but for `Done`, which the app has too.
const OF_NOTION: [&str; 2] = ["Not started", "In progress"];

/// What a column of the database is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Status,
    Title,
    Url,
    File,
    Tags,
    Venue,
    Year,
    Authors,
}

impl Field {
    fn schema(self) -> Value {
        match self {
            Field::Status => {
                let options = ProjectStatus::ALL.map(status_option);
                json!({ "status": { "options": options } })
            }
            Field::Title => json!({ "title": {} }),
            Field::Url => json!({ "url": {} }),
            Field::File => json!({ "files": {} }),
            Field::Tags => json!({ "multi_select": {} }),
            Field::Venue => json!({ "select": {} }),
            Field::Year => json!({ "number": {} }),
            Field::Authors => json!({ "rich_text": {} }),
        }
    }
}

/// As the app calls them in English, the language of the names of the columns.
fn name_of(status: ProjectStatus) -> &'static str {
    match status {
        ProjectStatus::Planned => "Pending",
        ProjectStatus::Reading => "Reading",
        ProjectStatus::Done => "Done",
    }
}

/// With one of the groups that each such column of Notion has.
fn status_option(status: ProjectStatus) -> Value {
    let (group, color) = match status {
        ProjectStatus::Planned => ("To-do", "default"),
        ProjectStatus::Reading => ("In progress", "blue"),
        ProjectStatus::Done => ("Complete", "green"),
    };
    json!({ "name": name_of(status), "group": group, "color": color })
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Primary {
    #[default]
    Computer,
    /// All papers are in Notion, and this computer has those that are read now.
    Notion,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredStorage")]
pub struct Storage {
    /// Every paper is kept in Notion too when it is [`Primary::Notion`].
    pub primary: Primary,
    /// Papers that Notion has too leave this computer when its PDFs take more than `capacity`.
    /// Counts only while every paper is kept in Notion.
    pub is_limited: bool,
    /// How much the PDFs on this computer may take.
    pub capacity: u64,
    /// How many of the papers opened most often stay beside those opened lately.
    pub often: u32,
    /// Only what Notion has too is removed without asking.
    pub removes_only_kept: bool,
}

impl Default for Storage {
    fn default() -> Storage {
        Storage {
            primary: Primary::Computer,
            is_limited: false,
            capacity: 1_000_000_000,
            often: 10,
            removes_only_kept: true,
        }
    }
}

#[derive(Deserialize)]
struct StoredStorage {
    primary: Primary,
    is_limited: Option<bool>,
    capacity: u64,
    often: u32,
    removes_only_kept: bool,
}

impl From<StoredStorage> for Storage {
    fn from(stored: StoredStorage) -> Storage {
        Storage {
            // A library without the field was always limited while Notion was its primary storage.
            is_limited: stored
                .is_limited
                .unwrap_or(stored.primary == Primary::Notion),
            primary: stored.primary,
            capacity: stored.capacity,
            often: stored.often,
            removes_only_kept: stored.removes_only_kept,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
}

/// The database that papers go to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub workspace: Workspace,
    /// The title of the page that the database is on, `None` before it was asked for.
    #[serde(default)]
    pub page: Option<String>,
    pub url: String,
    data_source_id: String,
    /// Its status has the names of the app.
    #[serde(default)]
    has_states: bool,
    /// Its columns stand in the order of [`Field`], and the names that Notion gives a new status
    /// are gone.
    #[serde(default)]
    is_tidy: bool,
    columns: BTreeMap<Field, String>,
    /// The most bytes of one file.
    pub limit: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refused {
    pub paper_key: String,
    pub title: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Progress {
    /// The paper that goes up now.
    pub title: String,
    pub papers_done: usize,
    pub papers: usize,
    pub bytes_done: u64,
    pub bytes: u64,
    /// From how fast it went so far. `None` before the first bytes have arrived.
    pub seconds_left: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StorageState {
    pub storage: Storage,
    pub workspaces: Vec<Workspace>,
    pub connection: Option<Connection>,
    pub progress: Option<Progress>,
    /// Too large for the workspace, so they stay on this computer.
    pub refused: Vec<Refused>,
    /// What the PDFs on this computer take.
    pub bytes_here: u64,
    pub papers_here: usize,
    pub papers_in_notion: usize,
}

/// A paper that could make room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Removable {
    pub paper_key: String,
    pub title: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StorageEvent {
    Progress(Progress),
    /// `refused` are those the user has not heard of yet.
    BackedUp {
        papers: usize,
        refused: Vec<Refused>,
    },
    Failed {
        error: ErrorDto,
    },
    /// More is here than the user wants, and only they can say what goes.
    Full {
        /// Not in Notion, so removing it loses the PDF.
        only_here: Removable,
        /// Stays for being read lately or often, but Notion has it.
        kept: Option<Removable>,
    },
    /// Papers have come or gone.
    Changed,
}

#[derive(Default)]
pub(crate) struct Memory {
    progress: Mutex<Option<Progress>>,
    turn: tokio::sync::Mutex<()>,
    /// Papers have come while others went up.
    is_wanted_again: Mutex<bool>,
    /// The limit of the workspace was asked for since the app was started.
    is_limit_fresh: AtomicBool,
}

struct Here {
    key: String,
    title: String,
    bytes: u64,
    sha256: String,
}

struct InNotion {
    /// `None` while it waits to go there.
    page_id: Option<String>,
    /// Of the PDF that is there, empty without one.
    sha256: String,
    properties: String,
}

impl InNotion {
    fn has_file(&self) -> bool {
        self.page_id.is_some() && !self.sha256.is_empty()
    }
}

/// What a paper lacks in Notion.
struct Missing {
    paper: Here,
    properties: Value,
    page_id: Option<String>,
    /// As in [`InNotion`], of the one that is there now.
    sha256: String,
    /// More than the file is to be written.
    is_changed: bool,
    has_file: bool,
}

pub struct Notion<'a> {
    core: &'a Core,
}

impl Core {
    pub fn notion(&self) -> Notion<'_> {
        Notion { core: self }
    }
}

fn account_of(workspace_id: &str) -> String {
    format!("notion:{workspace_id}")
}

fn cut(text: &str, longest: usize) -> String {
    text.chars().take(longest).collect()
}

/// Notion takes no comma in an option.
fn option(name: &str) -> Value {
    json!({ "name": cut(&name.replace(',', " "), LONGEST_NAME) })
}

impl Notion<'_> {
    async fn stored<T: DeserializeOwned + Default>(&self, key: &str) -> Result<T, CoreError> {
        let library = self.core.library()?;
        let value: Option<String> = sqlx::query_scalar("SELECT value FROM settings WHERE key = ?")
            .bind(key)
            .fetch_optional(library.store.pool())
            .await?;
        Ok(match value {
            Some(value) => serde_json::from_str(&value)?,
            None => T::default(),
        })
    }

    async fn store(&self, key: &str, value: &impl Serialize) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("INSERT OR REPLACE INTO settings (key, value) VALUES (?, ?)")
            .bind(key)
            .bind(serde_json::to_string(value)?)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    fn api(&self, workspace_id: &str) -> Result<Api, CoreError> {
        let token = self
            .core
            .credential_store()
            .get(&account_of(workspace_id))?;
        Api::new(token.ok_or(CoreError::KeyRejected("Notion"))?)
    }

    pub async fn state(&self) -> Result<StorageState, CoreError> {
        let here = self.here().await?;
        let there = self.in_notion().await?;
        let progress = self.memory().progress.lock();
        let progress = progress.unwrap_or_else(|p| p.into_inner()).clone();
        Ok(StorageState {
            storage: self.stored(STORAGE).await?,
            workspaces: self.stored(WORKSPACES).await?,
            connection: self.stored(CONNECTION).await?,
            progress,
            refused: self.refused(false).await?,
            bytes_here: here.iter().map(|paper| paper.bytes).sum(),
            papers_here: here.len(),
            papers_in_notion: there.values().filter(|one| one.has_file()).count(),
        })
    }

    fn memory(&self) -> &Memory {
        self.core.notion_memory()
    }

    /// Keeps a personal access token in the keychain when Notion accepts it. There is one for each
    /// workspace.
    pub async fn add_workspace(&self, token: &str) -> Result<Workspace, CoreError> {
        let token = crate::credentials::pasted_key(token, "Notion")?;
        let account = Api::new(Secret::new(token.to_owned()))?.account().await?;
        if account.is_internal {
            return Err(CoreError::InternalNotionToken);
        }
        let store = self.core.credential_store();
        store.set(&account_of(&account.workspace_id), token)?;
        let workspace = Workspace {
            id: account.workspace_id,
            name: account.workspace,
        };
        let mut all: Vec<Workspace> = self.stored(WORKSPACES).await?;
        all.retain(|one| one.id != workspace.id);
        all.push(workspace.clone());
        self.store(WORKSPACES, &all).await?;
        Ok(workspace)
    }

    /// Forgets the token. What is in Notion stays there. Fails while papers are kept there.
    pub async fn remove_workspace(&self, id: &str) -> Result<(), CoreError> {
        let connection: Option<Connection> = self.stored(CONNECTION).await?;
        if connection.is_some_and(|connection| connection.workspace.id == id) {
            return Err(CoreError::InvalidInput(
                "papers are kept in this workspace".to_owned(),
            ));
        }
        self.core.credential_store().delete(&account_of(id))?;
        let mut all: Vec<Workspace> = self.stored(WORKSPACES).await?;
        all.retain(|one| one.id != id);
        self.store(WORKSPACES, &all).await
    }

    pub async fn pages(&self, workspace: &str, title: &str) -> Result<Vec<NotionPage>, CoreError> {
        self.api(workspace)?.pages(title).await
    }

    pub async fn is_page_empty(&self, workspace: &str, page: &str) -> Result<bool, CoreError> {
        self.api(workspace)?.is_empty(page).await
    }

    /// Makes the database that papers go to, on an empty page. Without one it makes a page, which is
    /// called like the database.
    pub async fn connect(
        &self,
        workspace_id: &str,
        page_id: Option<&str>,
        title: &str,
        columns: BTreeMap<Field, String>,
    ) -> Result<Connection, CoreError> {
        let columns: BTreeMap<Field, String> = columns
            .into_iter()
            .map(|(field, name)| (field, name.trim().to_owned()))
            .collect();
        let names: BTreeSet<&String> = columns.values().collect();
        let has_needed = [Field::Title, Field::File]
            .iter()
            .all(|f| columns.contains_key(f));
        if !has_needed || names.len() < columns.len() || names.iter().any(|name| name.is_empty()) {
            return Err(CoreError::InvalidInput(
                "the columns need different names, and one for the title and the file".to_owned(),
            ));
        }
        let away = self.away().await?.len();
        if away > 0 {
            return Err(CoreError::InvalidInput(format!(
                "{away} papers are only in the database in use now, open them first to have them here"
            )));
        }
        let api = self.api(workspace_id)?;
        let account = api.account().await?;
        let (page_id, page) = match page_id {
            Some(id) if !api.is_empty(id).await? => {
                return Err(CoreError::Notion("the page is not empty".to_owned()));
            }
            Some(id) => (id.to_owned(), api.page_title(id).await?),
            None => (api.create_private_page(title).await?, title.to_owned()),
        };
        let made = api.create_database(&page_id, title, &columns).await?;
        let connection = Connection {
            workspace: Workspace {
                id: workspace_id.to_owned(),
                name: account.workspace,
            },
            page: Some(page),
            has_states: false,
            is_tidy: false,
            url: made.url,
            data_source_id: made.data_source_id,
            columns,
            limit: account.limit,
        };
        let library = self.core.library()?;
        // The pages of another database are not in this one.
        for clear in ["DELETE FROM papers_in_notion", "DELETE FROM papers_refused"] {
            sqlx::query(clear).execute(library.store.pool()).await?;
        }
        self.store(CONNECTION, &connection).await?;
        Ok(connection)
    }

    /// Asks Notion what the workspace and the page are called now. Does nothing without a database.
    pub async fn look_up_names(&self) -> Result<(), CoreError> {
        let Some(mut connection) = self.stored::<Option<Connection>>(CONNECTION).await? else {
            return Ok(());
        };
        let api = self.api(&connection.workspace.id)?;
        connection.workspace.name = api.account().await?.workspace;
        connection.page = Some(api.title_above(&connection.data_source_id).await?);
        // It may have been arranged meanwhile.
        let Some(now) = self.stored::<Option<Connection>>(CONNECTION).await? else {
            return Ok(());
        };
        if now.data_source_id != connection.data_source_id {
            return Ok(());
        }
        let (workspace, page) = (connection.workspace, connection.page);
        let now = Connection {
            workspace,
            page,
            ..now
        };
        self.store(CONNECTION, &Some(now)).await
    }

    pub async fn set_storage(&self, storage: &Storage) -> Result<(), CoreError> {
        let connection: Option<Connection> = self.stored(CONNECTION).await?;
        if storage.primary == Primary::Notion && connection.is_none() {
            return Err(CoreError::InvalidInput(
                "no database in Notion is chosen".to_owned(),
            ));
        }
        self.store(STORAGE, storage).await
    }

    /// Lets a paper go to Notion too, whatever the primary storage is.
    pub async fn want(&self, paper_key: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("INSERT OR IGNORE INTO papers_in_notion (paper_key) VALUES (?)")
            .bind(paper_key)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub(crate) async fn opened(&self, paper_key: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query(
            "INSERT INTO paper_openings (paper_key, times, opened_at) VALUES (?1, 1, ?2) \
             ON CONFLICT (paper_key) DO UPDATE SET times = times + 1, opened_at = ?2",
        )
        .bind(paper_key)
        .bind(now())
        .execute(library.store.pool())
        .await?;
        Ok(())
    }

    async fn here(&self) -> Result<Vec<Here>, CoreError> {
        let library = self.core.library()?;
        let rows = sqlx::query(
            "SELECT l.paper_key, l.sha256, COALESCE(p.name, l.identity_title) AS title \
             FROM local_papers l LEFT JOIN projects p ON p.root_paper_key = l.paper_key",
        )
        .fetch_all(library.store.pool())
        .await?;
        let mut here = BTreeMap::new();
        for row in rows {
            let key: String = row.try_get("paper_key")?;
            let path = library.layout.pdf_path(&key);
            let Ok(about) = std::fs::metadata(&path) else {
                continue;
            };
            let stored: Option<String> = row.try_get("sha256")?;
            let sha256 = match stored {
                Some(sha256) => sha256,
                None => hex(&sha256_file(&path)?),
            };
            let title: Option<String> = row.try_get("title")?;
            let paper = Here {
                title: title.unwrap_or_else(|| key.clone()),
                bytes: about.len(),
                sha256,
                key: key.clone(),
            };
            here.insert(key, paper);
        }
        Ok(here.into_values().collect())
    }

    async fn in_notion(&self) -> Result<HashMap<String, InNotion>, CoreError> {
        let library = self.core.library()?;
        let rows = sqlx::query("SELECT * FROM papers_in_notion")
            .fetch_all(library.store.pool())
            .await?;
        rows.iter()
            .map(|row| {
                let there = InNotion {
                    page_id: row.try_get("page_id")?,
                    sha256: row.try_get("sha256")?,
                    properties: row.try_get("properties")?,
                };
                Ok((row.try_get("paper_key")?, there))
            })
            .collect()
    }

    /// The papers that are only in Notion, with the hash of their PDF.
    pub(crate) async fn away(&self) -> Result<Vec<(String, String)>, CoreError> {
        let library = self.core.library()?;
        let there = self.in_notion().await?.into_iter();
        Ok(there
            .filter(|(key, one)| one.has_file() && !library.layout.is_held(key))
            .map(|(key, one)| (key, one.sha256))
            .collect())
    }

    async fn refused(&self, only_untold: bool) -> Result<Vec<Refused>, CoreError> {
        let library = self.core.library()?;
        let rows = sqlx::query(
            "SELECT r.paper_key, r.bytes, COALESCE(p.name, l.identity_title, r.paper_key) AS title \
             FROM papers_refused r LEFT JOIN local_papers l ON l.paper_key = r.paper_key \
             LEFT JOIN projects p ON p.root_paper_key = r.paper_key \
             WHERE r.is_told <= ? GROUP BY r.paper_key ORDER BY r.bytes DESC",
        )
        .bind(!only_untold)
        .fetch_all(library.store.pool())
        .await?;
        rows.iter()
            .map(|row| {
                Ok(Refused {
                    paper_key: row.try_get("paper_key")?,
                    title: row.try_get("title")?,
                    bytes: row.try_get::<i64, _>("bytes")? as u64,
                })
            })
            .collect()
    }

    /// Brings what is missing to Notion, then makes room on this computer. When it is running
    /// already, that run goes over the papers once more.
    pub async fn back_up(&self, tell: impl Fn(StorageEvent)) {
        *self.again() = true;
        let Ok(_turn) = self.memory().turn.try_lock() else {
            return;
        };
        while std::mem::take(&mut *self.again()) {
            let done = self.bring_all(&tell).await;
            *self.progress() = None;
            let done = match done {
                Ok(()) => self.make_room(&tell).await,
                Err(e) => Err(e),
            };
            if let Err(error) = done {
                let error = ErrorDto::from(error);
                return tell(StorageEvent::Failed { error });
            }
        }
    }

    fn again(&self) -> std::sync::MutexGuard<'_, bool> {
        let again = self.memory().is_wanted_again.lock();
        again.unwrap_or_else(|p| p.into_inner())
    }

    fn progress(&self) -> std::sync::MutexGuard<'_, Option<Progress>> {
        let progress = self.memory().progress.lock();
        progress.unwrap_or_else(|p| p.into_inner())
    }

    async fn bring_all(&self, tell: &impl Fn(StorageEvent)) -> Result<(), CoreError> {
        let Some(mut connection) = self.stored::<Option<Connection>>(CONNECTION).await? else {
            return Ok(());
        };
        let storage: Storage = self.stored(STORAGE).await?;
        let library = self.core.library()?;
        let pool = library.store.pool();
        let there = self.in_notion().await?;
        let mut here = self.here().await?;
        here.retain(|paper| storage.primary == Primary::Notion || there.contains_key(&paper.key));
        if here.is_empty() {
            return Ok(());
        }
        let mut missing = Vec::new();
        for paper in here {
            let properties = self.properties(&connection, &paper).await?;
            let there = there.get(&paper.key).filter(|one| one.page_id.is_some());
            let old = there.and_then(|one| serde_json::from_str::<Value>(&one.properties).ok());
            let sha256 = there.map(|one| one.sha256.clone()).unwrap_or_default();
            let one = Missing {
                is_changed: old.as_ref() != Some(&properties),
                has_file: sha256 != paper.sha256,
                page_id: there.and_then(|one| one.page_id.clone()),
                sha256,
                paper,
                properties,
            };
            if one.is_changed || one.has_file {
                missing.push(one);
            }
        }
        let fits = |bytes: u64| bytes <= connection.limit;
        let is_limit_fresh = self.memory().is_limit_fresh.load(Ordering::Relaxed);
        let has_new = missing
            .iter()
            .any(|one| one.is_changed || fits(one.paper.bytes));
        let known = self.refused(false).await?;
        let is_known = |key: &str| known.iter().any(|refused| refused.paper_key == key);
        let has_unknown = missing.iter().any(|one| !is_known(&one.paper.key));
        let has_nothing_to_send =
            !has_new && !has_unknown && (missing.is_empty() || is_limit_fresh);
        if has_nothing_to_send && connection.is_tidy {
            return Ok(());
        }
        let api = self.api(&connection.workspace.id)?;
        // A workspace that is paid for since then takes more.
        connection.limit = api.account().await?.limit;
        if !connection.has_states {
            let status = connection.columns.get(&Field::Status);
            if let Some(status) = status {
                let options = ProjectStatus::ALL.map(status_option);
                api.add_options(&connection.data_source_id, status, &options)
                    .await?;
            }
            connection.has_states = true;
        }
        self.memory().is_limit_fresh.store(true, Ordering::Relaxed);
        self.store(CONNECTION, &connection).await?;
        sqlx::query("DELETE FROM papers_refused WHERE bytes <= ?")
            .bind(connection.limit as i64)
            .execute(pool)
            .await?;
        for Missing { paper, has_file, .. } in &mut missing {
            if *has_file && paper.bytes > connection.limit {
                *has_file = false;
                sqlx::query(
                    "INSERT OR IGNORE INTO papers_refused (paper_key, bytes) VALUES (?, ?)",
                )
                .bind(&paper.key)
                .bind(paper.bytes as i64)
                .execute(pool)
                .await?;
            }
        }
        missing.retain(|one| one.is_changed || one.has_file);
        let (papers, bytes) = missing
            .iter()
            .filter(|one| one.has_file)
            .fold((0, 0), |sum, one| (sum.0 + 1, sum.1 + one.paper.bytes));
        let started = Instant::now();
        let (mut papers_done, mut bytes_done) = (0, 0);
        for one in missing {
            let Missing {
                paper,
                properties,
                page_id,
                has_file,
                ..
            } = one;
            let report = |sent: u64| {
                let bytes_done = bytes_done + sent;
                let left = (bytes - bytes_done) as f64;
                let speed = bytes_done as f64 / started.elapsed().as_secs_f64();
                let progress = Progress {
                    title: paper.title.clone(),
                    papers_done,
                    papers,
                    bytes_done,
                    bytes,
                    seconds_left: (bytes_done > 0).then(|| (left / speed).ceil() as u64),
                };
                *self.progress() = Some(progress.clone());
                tell(StorageEvent::Progress(progress));
            };
            let mut written = properties.clone();
            if has_file {
                report(0);
                let bytes = {
                    // It cannot be removed while it is read.
                    let keys = library.keys.read().await;
                    let path = library.layout.pdf_path(keys.now(&paper.key));
                    tokio::task::spawn_blocking(move || {
                        std::fs::read(&path).map_err(|e| io_at(&path, e))
                    })
                    .await
                    .map_err(|e| CoreError::Io(e.to_string()))??
                };
                let longest = LONGEST_NAME - ".pdf".len();
                let name = format!("{}.pdf", cut(&file_name(&paper.title), longest));
                let upload = api.upload(&name, &bytes, report).await?;
                written[&connection.columns[&Field::File]] = json!({ "files": [
                    { "type": "file_upload", "file_upload": { "id": upload }, "name": name }
                ] });
            }
            let was_there = page_id.is_some();
            let is_updated = match &page_id {
                Some(id) => api.update_page(id, written.clone()).await?,
                None => false,
            };
            let page_id = match page_id.filter(|_| is_updated) {
                Some(id) => Some(id),
                None if has_file || !was_there => {
                    Some(api.create_page(&connection.data_source_id, written).await?)
                }
                // The user has deleted the page. The next run brings the paper anew.
                None => None,
            };
            // The paper may have another key since, and another database may be in use.
            let keys = library.keys.read().await;
            let paper_key = keys.now(&paper.key);
            if !self.is_in_use(&connection).await? {
                *self.again() = true;
                return Ok(());
            }
            let page_id = match page_id {
                Some(id) => id,
                None => {
                    sqlx::query(
                        "UPDATE papers_in_notion SET page_id = NULL, sha256 = '' WHERE paper_key = ?",
                    )
                    .bind(paper_key)
                    .execute(pool)
                    .await?;
                    *self.again() = true;
                    continue;
                }
            };
            sqlx::query(
                "INSERT OR REPLACE INTO papers_in_notion (paper_key, page_id, sha256, properties) \
                 VALUES (?, ?, ?, ?)",
            )
            .bind(paper_key)
            .bind(&page_id)
            .bind(if has_file { &paper.sha256 } else { &one.sha256 })
            .bind(properties.to_string())
            .execute(pool)
            .await?;
            if has_file {
                papers_done += 1;
                bytes_done += paper.bytes;
            }
        }
        // After the papers, which do not depend on it.
        if !connection.is_tidy && self.is_in_use(&connection).await? {
            let columns: Vec<&String> = connection.columns.values().collect();
            api.order_columns(&connection.data_source_id, &columns)
                .await?;
            // Only now that no paper of the app has them.
            if let Some(status) = connection.columns.get(&Field::Status) {
                api.remove_unused(&connection.data_source_id, status, &OF_NOTION)
                    .await?;
            }
            connection.is_tidy = true;
            self.store(CONNECTION, &connection).await?;
        }
        let refused = self.refused(true).await?;
        sqlx::query("UPDATE papers_refused SET is_told = 1")
            .execute(pool)
            .await?;
        if papers > 0 || !refused.is_empty() {
            tell(StorageEvent::BackedUp { papers, refused });
        }
        Ok(())
    }

    async fn is_in_use(&self, connection: &Connection) -> Result<bool, CoreError> {
        let now: Option<Connection> = self.stored(CONNECTION).await?;
        Ok(now.is_some_and(|now| now.data_source_id == connection.data_source_id))
    }

    /// The columns of a paper but the file.
    async fn properties(&self, to: &Connection, paper: &Here) -> Result<Value, CoreError> {
        let known = self.core.papers().get(&paper.key).await?;
        let identity = known.map(|known| known.identity).unwrap_or_default();
        let library = self.core.library()?;
        let project = sqlx::query("SELECT id, status FROM projects WHERE root_paper_key = ?")
            .bind(&paper.key)
            .fetch_optional(library.store.pool())
            .await?;
        let (mut status, mut tags) = (None, Vec::new());
        if let Some(project) = project {
            status = Some(serde_json::from_value(json!(
                project.try_get::<String, _>("status")?
            ))?);
            tags = sqlx::query_scalar(
                "SELECT t.name FROM tags t JOIN project_tags p ON p.tag_id = t.id \
                 WHERE p.project_id = ? ORDER BY t.name",
            )
            .bind(project.try_get::<String, _>("id")?)
            .fetch_all(library.store.pool())
            .await?;
        }
        let tags: Vec<Value> = tags.iter().map(|tag: &String| option(tag)).collect();
        let address = match (&identity.arxiv_id, &identity.doi) {
            (Some(id), _) => Some(format!("https://arxiv.org/abs/{id}")),
            (None, Some(doi)) => Some(format!("https://doi.org/{doi}")),
            (None, None) => paper_key::is_work_id(&paper.key)
                .then(|| format!("https://openalex.org/{}", paper.key)),
        };
        let written = |text: &str| json!([{ "text": { "content": cut(text, LONGEST_TEXT) } }]);
        let mut properties = json!({});
        for (field, name) in &to.columns {
            properties[name] = match field {
                Field::File => continue,
                Field::Title => json!({ "title": written(&paper.title) }),
                Field::Url => json!({ "url": address }),
                Field::Tags => json!({ "multi_select": tags }),
                Field::Venue => {
                    let venue = identity.venue.as_deref();
                    let short = venue.and_then(short_name);
                    json!({ "select": short.as_deref().or(venue).map(option) })
                }
                Field::Year => json!({ "number": identity.year }),
                Field::Authors => json!({ "rich_text": written(&identity.authors.join(", ")) }),
                Field::Status => {
                    let status = status.unwrap_or(ProjectStatus::Planned);
                    json!({ "status": { "name": name_of(status) } })
                }
            };
        }
        Ok(properties)
    }

    /// Fetches the PDF of a paper that is only in Notion. Does nothing for any other paper.
    pub(crate) async fn bring_back(&self, paper_key: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        // Not held meanwhile, as it can take minutes.
        let now = library.keys.read().await.now(paper_key).to_owned();
        let paper_key = now.as_str();
        if library.layout.is_held(paper_key) {
            return Ok(());
        }
        let there = self.in_notion().await?.remove(paper_key);
        let Some(there) = there.filter(InNotion::has_file) else {
            return Ok(());
        };
        let bytes = self.file_of(&there).await?;
        let (layout, key) = (library.layout.clone(), paper_key.to_owned());
        tokio::task::spawn_blocking(move || layout.write_pdf(&key, &bytes))
            .await
            .map_err(|e| CoreError::Io(e.to_string()))??;
        Ok(())
    }

    /// The PDF as it was brought to Notion. Fails when it is not there any more.
    async fn file_of(&self, there: &InNotion) -> Result<Vec<u8>, CoreError> {
        let connection: Option<Connection> = self.stored(CONNECTION).await?;
        let (Some(to), Some(page_id)) = (connection, &there.page_id) else {
            return Err(CoreError::Notion("the paper is not in Notion".to_owned()));
        };
        let api = self.api(&to.workspace.id)?;
        let bytes = api.file_of(page_id, &to.columns[&Field::File]).await?;
        if hex(&Sha256::digest(&bytes)) != there.sha256 {
            return Err(CoreError::Notion(
                "the file in Notion is not the one that was put there".to_owned(),
            ));
        }
        Ok(bytes)
    }

    /// Whether the PDF that is here now can be had again from Notion.
    async fn is_safe_there(&self, there: &InNotion, path: &Path) -> Result<bool, CoreError> {
        let connection: Option<Connection> = self.stored(CONNECTION).await?;
        let (Some(to), Some(page_id)) = (connection, &there.page_id) else {
            return Ok(false);
        };
        if !self.api(&to.workspace.id)?.has_page(page_id).await? {
            return Ok(false);
        }
        self.file_of(there).await?;
        // Another program may have changed the file since it was brought there.
        Ok(hex(&sha256_file(path)?) == there.sha256)
    }

    /// Removes the PDF of a paper from this computer and nothing else of it. `loses_it` when Notion
    /// does not have it.
    pub async fn remove_here(&self, paper_key: &str, loses_it: bool) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let path = library.layout.pdf_path(paper_key);
        let there = self.in_notion().await?.remove(paper_key);
        if !loses_it {
            let is_there = match &there {
                Some(there) => self.is_safe_there(there, &path).await?,
                None => false,
            };
            if !is_there {
                return Err(CoreError::InvalidInput(format!(
                    "{paper_key} is not in Notion"
                )));
            }
        }
        // Nobody reads a PDF meanwhile.
        let _alone = library.keys.write().await;
        std::fs::remove_file(&path).map_err(|e| io_at(&path, e))
    }

    /// Removes papers until the rest fits. The papers opened last stay as far as they fit, then
    /// those opened most often.
    async fn make_room(&self, tell: &impl Fn(StorageEvent)) -> Result<(), CoreError> {
        let storage: Storage = self.stored(STORAGE).await?;
        if storage.primary != Primary::Notion || !storage.is_limited {
            return Ok(());
        }
        let here = self.here().await?;
        let mut used: u64 = here.iter().map(|paper| paper.bytes).sum();
        if used <= storage.capacity {
            return Ok(());
        }
        let library = self.core.library()?;
        let mut openings: HashMap<String, (i64, String)> = HashMap::new();
        for row in sqlx::query("SELECT paper_key, times, opened_at FROM paper_openings")
            .fetch_all(library.store.pool())
            .await?
        {
            let opened = (row.try_get("times")?, row.try_get("opened_at")?);
            openings.insert(row.try_get("paper_key")?, opened);
        }
        let never = (0, String::new());
        let opened = |paper: &&Here| openings.get(&paper.key).unwrap_or(&never).clone();
        let mut lately: Vec<&Here> = here.iter().collect();
        lately.sort_by_key(|paper| std::cmp::Reverse(opened(paper).1));
        let mut often = lately.clone();
        often.sort_by_key(|paper| std::cmp::Reverse(opened(paper).0));
        often.retain(|paper| opened(paper).0 > 0);
        often.truncate(storage.often as usize);

        let (mut stay, mut room) = (HashSet::new(), storage.capacity);
        for paper in &lately {
            let Some(rest) = room.checked_sub(paper.bytes) else {
                break;
            };
            (room, _) = (rest, stay.insert(&paper.key));
        }
        for paper in &often {
            if stay.contains(&paper.key) {
                continue;
            }
            if let Some(rest) = room.checked_sub(paper.bytes) {
                (room, _) = (rest, stay.insert(&paper.key));
            }
        }
        let there = self.in_notion().await?;
        let is_kept = |paper: &Here| {
            let one = there.get(&paper.key);
            one.is_some_and(|one| one.page_id.is_some() && one.sha256 == paper.sha256)
        };
        let mut has_changed = false;
        // Two papers can be seen next to each other, and they were opened last.
        let going = lately.iter().skip(2).rev();
        for paper in going.clone().filter(|paper| !stay.contains(&paper.key)) {
            if used <= storage.capacity {
                break;
            }
            if is_kept(paper) && self.remove_here(&paper.key, false).await.is_ok() {
                used -= paper.bytes;
                has_changed = true;
            }
        }
        if has_changed {
            tell(StorageEvent::Changed);
        }
        if used <= storage.capacity || storage.removes_only_kept {
            return Ok(());
        }
        let as_removable = |paper: &&Here| Removable {
            paper_key: paper.key.clone(),
            title: paper.title.clone(),
            bytes: paper.bytes,
        };
        let is_here = |paper: &&&Here| library.layout.is_held(&paper.key);
        let only_here = going.clone().filter(is_here).find(|paper| !is_kept(paper));
        let kept = going.clone().filter(is_here).find(|paper| is_kept(paper));
        if let Some(only_here) = only_here {
            tell(StorageEvent::Full {
                only_here: as_removable(only_here),
                kept: kept.map(as_removable),
            });
        }
        Ok(())
    }
}

/// Without the characters that a file name cannot have on Windows.
fn file_name(title: &str) -> String {
    let allowed = |c: char| !c.is_control() && !"\\/:*?\"<>|".contains(c);
    let name: String = title
        .chars()
        .map(|c| if allowed(c) { c } else { ' ' })
        .collect();
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}
