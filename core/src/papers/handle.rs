//! Importing, opening, promoting and forgetting the papers a library holds.

use super::{fs, Layout};
use crate::error::{io_at, CoreError};
use crate::extraction::ExtractionView;
use crate::facade::Core;
use crate::geometry::{PageSize, PAGE_GAP_PT};
use crate::identifiers::{identifier_from, Identifier};
use crate::openalex::model::Work;
use crate::paper_key;
use crate::pdf::apart::{self, ask, ask_alone};
use crate::pdf::tasks::{Check, PageSizes, ReadIds};
use crate::util::{hex, now, sha256_file};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, Row, Sqlite, Transaction};
use std::path::{Path, PathBuf};

/// What a paper is known by: what its PDF stores about itself until OpenAlex identifies it, and what
/// the user wrote instead.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperIdentity {
    pub doi: Option<String>,
    pub arxiv_id: Option<String>,
    pub title: Option<String>,
    #[serde(default)]
    pub authors: Vec<String>,
    pub year: Option<i32>,
    #[serde(default)]
    pub venue: Option<String>,
}

/// The fields of an identity that the user wrote, by their names.
type Edits = Map<String, Value>;

impl PaperIdentity {
    fn fields(&self) -> Result<Edits, CoreError> {
        let mut fields: Edits = serde_json::from_value(serde_json::to_value(self)?)?;
        // The title the user writes is the name of the project.
        fields.remove("title");
        Ok(fields)
    }

    /// The fields in which another one differs.
    fn changed_in(&self, other: &PaperIdentity) -> Result<Edits, CoreError> {
        let own = self.fields()?;
        let fields = other.fields()?.into_iter();
        Ok(fields
            .filter(|(name, v)| own.get(name) != Some(v))
            .collect())
    }

    fn with(&self, edits: &Edits) -> Result<PaperIdentity, CoreError> {
        let mut fields = self.fields()?;
        fields.extend(edits.clone());
        let edited: PaperIdentity = serde_json::from_value(Value::Object(fields))?;
        Ok(PaperIdentity {
            title: self.title.clone(),
            ..edited
        })
    }

    /// What the paper can be looked up by.
    pub(crate) fn identifier(&self) -> Option<Identifier> {
        let arxiv_id = self.arxiv_id.clone().map(Identifier::ArxivId);
        arxiv_id.or_else(|| self.doi.as_deref().and_then(identifier_from))
    }
}

impl From<&Work> for PaperIdentity {
    fn from(work: &Work) -> PaperIdentity {
        PaperIdentity {
            doi: work.normalized_doi(),
            arxiv_id: work
                .identifiers()
                .into_iter()
                .find_map(|identifier| match identifier {
                    Identifier::ArxivId(id) => Some(id),
                    Identifier::Doi(_) => None,
                }),
            title: work.resolved_title().map(str::to_owned),
            authors: work.authors().into_iter().map(|a| a.name).collect(),
            year: work.publication_year,
            venue: work.venue().map(str::to_owned),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalPaper {
    pub paper_key: String,
    /// The bytes came from the user, not from an open-access fetch.
    pub is_local_only: bool,
    pub identity: PaperIdentity,
    pub imported_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportedPaper {
    pub paper: LocalPaper,
    /// The same bytes were already in the library, so nothing was copied.
    pub already_held: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaperView {
    pub paper_key: String,
    pub pages: Vec<PageSize>,
    /// The space between two pages of the column that notes are placed in, in points.
    pub page_gap: f64,
    pub local: Option<LocalPaper>,
    /// What is kept of an earlier reading.
    pub extraction: Option<ExtractionView>,
    /// The PDF was not read yet, or by an older reader: [`Extraction::view`] has more to say.
    ///
    /// [`Extraction::view`]: crate::extraction::Extraction::view
    pub needs_reading: bool,
}

const COLUMNS: &str = "paper_key, is_local_only, identity_doi, identity_arxiv_id, identity_title, identity_authors, identity_year, identity_venue, imported_at";

fn paper_from(row: &SqliteRow) -> Result<LocalPaper, CoreError> {
    Ok(LocalPaper {
        paper_key: row.try_get("paper_key")?,
        is_local_only: row.try_get::<i64, _>("is_local_only")? == 1,
        identity: PaperIdentity {
            doi: row.try_get("identity_doi")?,
            arxiv_id: row.try_get("identity_arxiv_id")?,
            title: row.try_get("identity_title")?,
            authors: serde_json::from_str(&row.try_get::<String, _>("identity_authors")?)
                .unwrap_or_default(),
            year: row
                .try_get::<Option<i64>, _>("identity_year")?
                .map(|y| y as i32),
            venue: row.try_get("identity_venue")?,
        },
        imported_at: row.try_get("imported_at")?,
    })
}

async fn on_disk<T, F>(f: F) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, CoreError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| CoreError::Io(e.to_string()))?
}

async fn digest(file: &Path) -> Result<String, CoreError> {
    let file = file.to_owned();
    on_disk(move || Ok(hex(&sha256_file(&file)?))).await
}

async fn rename_pdf(from: &Path, to: &Path) -> Result<(), CoreError> {
    let (from, to) = (from.to_owned(), to.to_owned());
    apart::with_files_closed(move || {
        std::fs::rename(&from, &to).map_err(|e| io_at(&to, e))?;
        to.parent().map_or(Ok(()), fs::sync_dir)
    })
    .await
}

async fn stored_in(file: &Path) -> Result<PaperIdentity, CoreError> {
    let file = file.to_owned();
    // PDFium opens some files whose structure cannot be read; those carry no identifier.
    let ids = ask_alone(ReadIds { path: file }).await.unwrap_or_default();
    Ok(PaperIdentity {
        doi: ids.doi,
        arxiv_id: ids.arxiv_id,
        ..PaperIdentity::default()
    })
}

/// The digest of a PDF and what it stores about itself. Fails when its pages cannot be shown.
async fn examine(source: &Path) -> Result<(String, PaperIdentity), CoreError> {
    let check = ask(Check {
        path: source.to_owned(),
    });
    let (sha256, (), stored) = tokio::try_join!(digest(source), check, stored_in(source))?;
    Ok((sha256, stored))
}

async fn edits_of(tx: &mut Transaction<'_, Sqlite>, paper_key: &str) -> Result<Edits, CoreError> {
    let edits: Option<String> =
        sqlx::query_scalar("SELECT edits FROM local_papers WHERE paper_key = ?")
            .bind(paper_key)
            .fetch_optional(&mut **tx)
            .await?;
    edits.map_or(Ok(Edits::new()), |edits| Ok(serde_json::from_str(&edits)?))
}

/// Writes what a paper is known by, with the edits of the user over it.
async fn write_identity(
    tx: &mut Transaction<'_, Sqlite>,
    paper_key: &str,
    identity: &PaperIdentity,
    edits: &Edits,
) -> Result<(), CoreError> {
    let identity = identity.with(edits)?;
    sqlx::query(
        "UPDATE local_papers SET identity_doi = ?, identity_arxiv_id = ?, identity_title = ?, identity_authors = ?, \
         identity_year = ?, identity_venue = ?, edits = ? WHERE paper_key = ?",
    )
    .bind(&identity.doi)
    .bind(&identity.arxiv_id)
    .bind(&identity.title)
    .bind(serde_json::to_string(&identity.authors)?)
    .bind(identity.year)
    .bind(&identity.venue)
    .bind(serde_json::to_string(edits)?)
    .bind(paper_key)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub struct Papers<'a> {
    core: &'a Core,
}

impl Core {
    pub fn papers(&self) -> Papers<'_> {
        Papers { core: self }
    }
}

impl Papers<'_> {
    pub(crate) fn layout(&self) -> Result<Layout, CoreError> {
        Ok(self.core.library()?.layout.clone())
    }

    pub fn held_keys(&self) -> Result<Vec<String>, CoreError> {
        self.layout()?.held_keys()
    }

    pub fn is_held(&self, paper_key: &str) -> Result<bool, CoreError> {
        Ok(self.layout()?.is_held(paper_key))
    }

    pub fn pdf_path(&self, paper_key: &str) -> Result<Option<PathBuf>, CoreError> {
        let layout = self.layout()?;
        Ok(layout
            .is_held(paper_key)
            .then(|| layout.pdf_path(paper_key)))
    }

    pub async fn get(&self, paper_key: &str) -> Result<Option<LocalPaper>, CoreError> {
        let library = self.core.library()?;
        let row = sqlx::query(AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM local_papers WHERE paper_key = ?"
        )))
        .bind(paper_key)
        .fetch_optional(library.store.pool())
        .await?;
        row.as_ref().map(paper_from).transpose()
    }

    pub async fn list(&self) -> Result<Vec<LocalPaper>, CoreError> {
        let library = self.core.library()?;
        let rows = sqlx::query(AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM local_papers ORDER BY imported_at"
        )))
        .fetch_all(library.store.pool())
        .await?;
        rows.iter().map(paper_from).collect()
    }

    /// Adds a PDF from disk. The same file is the same paper, also after that was promoted. Which
    /// work it is stays open until [`crate::openalex::OpenAlex::resolve_held_paper`].
    pub async fn import_local_pdf(&self, source: &Path) -> Result<ImportedPaper, CoreError> {
        let library = self.core.library()?;
        let (sha256, stored) = examine(source).await?;
        let known: Option<String> = sqlx::query_scalar(
            "SELECT paper_key FROM local_papers WHERE sha256 = ? ORDER BY imported_at",
        )
        .bind(&sha256)
        .fetch_optional(library.store.pool())
        .await?;
        let already_held = known
            .as_deref()
            .is_some_and(|key| library.layout.is_held(key));
        let key = known.unwrap_or_else(|| paper_key::provisional(&sha256));
        if !already_held {
            self.put(source, &key, &sha256, stored).await?;
        }
        Ok(ImportedPaper {
            paper: self.require(&key).await?,
            already_held,
        })
    }

    /// Makes a PDF from disk the one of a paper whose key is known, in place of any it had.
    pub async fn import_pdf_as(
        &self,
        source: &Path,
        paper_key: &str,
    ) -> Result<LocalPaper, CoreError> {
        paper_key::require_valid(paper_key)?;
        let (sha256, stored) = examine(source).await?;
        self.put(source, paper_key, &sha256, stored).await?;
        self.require(paper_key).await
    }

    /// Adds a PDF of a paper that OpenAlex has not told the work of.
    pub(crate) async fn keep_fetched(
        &self,
        pdf: Vec<u8>,
        sha256: &str,
        identity: &PaperIdentity,
    ) -> Result<LocalPaper, CoreError> {
        let (layout, paper_key) = (self.layout()?, paper_key::provisional(sha256));
        let key = paper_key.clone();
        on_disk(move || layout.write_pdf(&key, &pdf)).await?;
        self.record(&paper_key, false, sha256, identity).await?;
        self.require(&paper_key).await
    }

    /// Makes a paper known by what was found of it, with the edits of the user over it.
    pub(crate) async fn describe(
        &self,
        paper_key: &str,
        identity: &PaperIdentity,
    ) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let mut tx = library.store.begin().await?;
        let edits = edits_of(&mut tx, paper_key).await?;
        write_identity(&mut tx, paper_key, identity, &edits).await?;
        Ok(tx.commit().await?)
    }

    pub(crate) async fn require(&self, paper_key: &str) -> Result<LocalPaper, CoreError> {
        self.get(paper_key)
            .await?
            .ok_or_else(|| CoreError::InvalidInput(format!("no held paper {paper_key}")))
    }

    async fn put(
        &self,
        source: &Path,
        paper_key: &str,
        sha256: &str,
        stored: PaperIdentity,
    ) -> Result<(), CoreError> {
        let identity = self.identity_of(source, paper_key, stored).await?;
        let (layout, file, key) = (self.layout()?, source.to_owned(), paper_key.to_owned());
        on_disk(move || layout.import_pdf(&key, &file)).await?;
        self.record(paper_key, true, sha256, &identity).await
    }

    async fn identity_of(
        &self,
        source: &Path,
        paper_key: &str,
        stored: PaperIdentity,
    ) -> Result<PaperIdentity, CoreError> {
        if paper_key::is_work_id(paper_key) {
            if let Ok(Some(work)) = self.core.openalex().work(paper_key).await {
                return Ok(PaperIdentity::from(&work));
            }
        }
        if let Some(known) = self.get(paper_key).await? {
            return Ok(known.identity);
        }
        Ok(PaperIdentity {
            title: source
                .file_stem()
                .map(|name| name.to_string_lossy().into_owned()),
            ..stored
        })
    }

    /// What the PDF of a paper stores about itself.
    pub(crate) async fn stored_identity(
        &self,
        paper_key: &str,
    ) -> Result<PaperIdentity, CoreError> {
        stored_in(&self.layout()?.require_held(paper_key)?).await
    }

    pub(crate) async fn record(
        &self,
        paper_key: &str,
        is_local_only: bool,
        sha256: &str,
        identity: &PaperIdentity,
    ) -> Result<(), CoreError> {
        let library = self.core.library()?;
        library.keys.write().await.take(paper_key);
        let mut tx = library.store.begin().await?;
        // What was read from another file says nothing about this one.
        for forget in [
            "DELETE FROM extractions WHERE paper_key = ?1",
            // A list that the user has changed stays, without the places in the other file.
            "DELETE FROM project_references AS listed WHERE paper_key = ?1 AND source_ordinal IS NOT NULL \
             AND NOT EXISTS (SELECT 1 FROM project_references own WHERE own.project_id = listed.project_id \
             AND own.paper_key = ?1 AND (own.origin = 'user' OR own.is_hidden))",
            "UPDATE project_references SET source_ordinal = NULL WHERE paper_key = ?1",
        ] {
            sqlx::query(AssertSqlSafe(format!(
                "{forget} AND NOT EXISTS (SELECT 1 FROM local_papers WHERE paper_key = ?1 AND sha256 = ?2)"
            )))
            .bind(paper_key)
            .bind(sha256)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO local_papers (paper_key, is_local_only, imported_at, sha256) VALUES (?, ?, ?, ?) \
             ON CONFLICT(paper_key) DO UPDATE SET is_local_only = excluded.is_local_only, sha256 = excluded.sha256"
        )
        .bind(paper_key)
        .bind(is_local_only)
        .bind(now())
        .bind(sha256)
        .execute(&mut *tx)
        .await?;
        let edits = edits_of(&mut tx, paper_key).await?;
        write_identity(&mut tx, paper_key, identity, &edits).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Opens a paper for reading, without waiting for its PDF to be read. Fails with `NotHeld` when its PDF is not in the folder.
    pub async fn open(&self, paper_key: &str) -> Result<PaperView, CoreError> {
        paper_key::require_valid(paper_key)?;
        self.core.notion().bring_back(paper_key).await?;
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        let path = library.layout.require_held(paper_key)?;
        self.core.unfinished().forget(&path)?;
        // What stays on this computer depends on it, the paper itself does not.
        let _ = self.core.notion().opened(paper_key).await;
        let kept = async {
            let extraction = self.core.extraction();
            // In this order, as a reading can end in between: what it found is never missed.
            let is_current = extraction.is_current(paper_key).await?;
            Ok((is_current, extraction.stored(paper_key).await?))
        };
        let pages = ask(PageSizes { path });
        let (pages, local, (is_current, extraction)) =
            tokio::try_join!(pages, self.get(paper_key), kept)?;
        Ok(PaperView {
            paper_key: paper_key.to_owned(),
            pages,
            page_gap: PAGE_GAP_PT,
            local,
            needs_reading: !is_current,
            extraction,
        })
    }

    /// Makes a paper known by what the user wrote, except for its title.
    pub(crate) async fn edit(
        &self,
        paper_key: &str,
        written: &PaperIdentity,
    ) -> Result<(), CoreError> {
        let known = self.require(paper_key).await?.identity;
        let library = self.core.library()?;
        let mut tx = library.store.begin().await?;
        let mut edits = edits_of(&mut tx, paper_key).await?;
        edits.extend(known.changed_in(written)?);
        write_identity(&mut tx, paper_key, &known, &edits).await?;
        Ok(tx.commit().await?)
    }

    /// Gives a paper the key and the identity of the work it is, with what the user writes along
    /// with it or else has written before. All that is kept under the old key joins what the Work
    /// ID already has. A Work ID that has a PDF keeps it.
    pub(crate) async fn promote(
        &self,
        paper_key: &str,
        work: &Work,
        written: Option<&PaperIdentity>,
    ) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let layout = &library.layout;
        let extracting = self.core.extracting(paper_key);
        let _is_not_read = extracting.lock().await;
        let mut keys = library.keys.write().await;
        let from = layout.pdf_path(paper_key);
        let to = layout.pdf_path(work.openalex_id());
        let keeps_own = to.is_file();
        let moves = !keeps_own && from.is_file();
        // The file goes first: a stop in between is made good by the next promotion, while a
        // record without its file would leave the paper unreadable.
        if moves {
            rename_pdf(&from, &to).await?;
        }
        if let Err(e) = self.rekey(paper_key, work, keeps_own, written).await {
            if moves {
                let _ = rename_pdf(&to, &from).await;
            }
            return Err(e);
        }
        keys.change(paper_key, work.openalex_id());
        if keeps_own {
            // Nothing refers to the copy any more, so one that stays behind does no harm.
            let _ = apart::with_files_closed(move || Ok(std::fs::remove_file(from)?)).await;
        }
        Ok(())
    }

    async fn rekey(
        &self,
        from: &str,
        work: &Work,
        keeps_own: bool,
        written: Option<&PaperIdentity>,
    ) -> Result<(), CoreError> {
        let to = work.openalex_id();
        let identity = PaperIdentity::from(work);
        let library = self.core.library()?;
        let mut tx = library.store.begin().await?;
        let edits = match written {
            Some(written) => identity.changed_in(written)?,
            None => {
                let mut edits = edits_of(&mut tx, from).await?;
                edits.extend(edits_of(&mut tx, to).await?);
                edits
            }
        };
        let is_known: bool =
            sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM local_papers WHERE paper_key = ?)")
                .bind(to)
                .fetch_one(&mut *tx)
                .await?;
        // These describe one file, so the rows of the PDF that stays are the ones kept.
        for (table, keeps_target) in [
            ("local_papers", keeps_own && is_known),
            ("extractions", keeps_own),
            ("papers_in_notion", keeps_own),
            ("papers_refused", keeps_own),
            ("paper_openings", keeps_own),
        ] {
            sqlx::query(AssertSqlSafe(format!(
                "DELETE FROM {table} WHERE paper_key = ?"
            )))
            .bind(if keeps_target { from } else { to })
            .execute(&mut *tx)
            .await?;
            sqlx::query(AssertSqlSafe(format!(
                "UPDATE {table} SET paper_key = ?2 WHERE paper_key = ?1"
            )))
            .bind(from)
            .bind(to)
            .execute(&mut *tx)
            .await?;
        }
        for statement in [
            "UPDATE projects SET root_paper_key = ?2 WHERE root_paper_key = ?1",
            // Of two tabs that become the same paper one stays, active when either was.
            "UPDATE project_tabs SET is_active = 1 WHERE paper_key = ?2 AND project_id IN \
             (SELECT project_id FROM project_tabs WHERE paper_key = ?1 AND is_active = 1)",
            "UPDATE project_tabs SET name = COALESCE(name, (SELECT o.name FROM project_tabs o \
             WHERE o.paper_key = ?1 AND o.project_id = project_tabs.project_id)) WHERE paper_key = ?2",
            "DELETE FROM project_tabs WHERE paper_key = ?1 AND project_id IN \
             (SELECT project_id FROM project_tabs WHERE paper_key = ?2)",
            "UPDATE project_tabs SET paper_key = ?2 WHERE paper_key = ?1",
            // Of two reference lists the work's stays, with what the user wrote in the other.
            "DELETE FROM project_references WHERE paper_key = ?1 AND origin != 'user' AND project_id IN \
             (SELECT project_id FROM project_references WHERE paper_key = ?2)",
            "UPDATE project_references SET paper_key = ?2 WHERE paper_key = ?1",
            "UPDATE highlights SET paper_key = ?2 WHERE paper_key = ?1",
            "UPDATE figure_edits SET paper_key = ?2 WHERE paper_key = ?1",
            "UPDATE sticky_notes SET paper_key = ?2 WHERE paper_key = ?1",
            "UPDATE text_boxes SET paper_key = ?2 WHERE paper_key = ?1",
            "UPDATE captures SET paper_key = ?2 WHERE paper_key = ?1",
        ] {
            sqlx::query(statement)
                .bind(from)
                .bind(to)
                .execute(&mut *tx)
                .await?;
        }
        write_identity(&mut tx, to, &identity, &edits).await?;
        // Now that the paper is known, OpenAlex has a reference list to ask for.
        sqlx::query("UPDATE extractions SET resolution = 'not_attempted' WHERE paper_key = ?")
            .bind(to)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Removes a paper's PDF and library row. Marks keyed on it are left in place: they are
    /// personal data, and a re-import of the same bytes gets the same key back.
    pub async fn forget(&self, paper_key: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let path = library.layout.pdf_path(paper_key);
        if path.is_file() {
            std::fs::remove_file(&path).map_err(|e| io_at(&path, e))?;
        }
        for forget in [
            "DELETE FROM local_papers WHERE paper_key = ?",
            "DELETE FROM papers_in_notion WHERE paper_key = ?",
            "DELETE FROM papers_refused WHERE paper_key = ?",
            "DELETE FROM paper_openings WHERE paper_key = ?",
        ] {
            sqlx::query(forget)
                .bind(paper_key)
                .execute(library.store.pool())
                .await?;
        }
        Ok(())
    }
}
