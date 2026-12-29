//! The project's editable reference list, each entry carrying the pages on which it is cited.

use crate::error::CoreError;
use crate::extraction::{ExtractionOutputs, Reference};
use crate::facade::Core;
use crate::openalex::model::Work;
use crate::util::{new_id, now};
use crate::venues;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, Row};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Author {
    /// `first`, `middle` or `last`.
    pub position: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceOrigin {
    /// As printed in the PDF's bibliography.
    Pdf,
    Openalex,
    User,
}

impl ReferenceOrigin {
    fn as_str(&self) -> &'static str {
        match self {
            ReferenceOrigin::Pdf => "pdf",
            ReferenceOrigin::Openalex => "openalex",
            ReferenceOrigin::User => "user",
        }
    }

    fn parse(value: &str) -> Result<Self, CoreError> {
        match value {
            "pdf" => Ok(ReferenceOrigin::Pdf),
            "openalex" => Ok(ReferenceOrigin::Openalex),
            "user" => Ok(ReferenceOrigin::User),
            other => Err(CoreError::Store(format!(
                "unknown reference origin {other:?}"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceKind {
    Conference,
    Journal,
    Preprint,
    Book,
    Chapter,
    Thesis,
    Report,
    Dataset,
    Software,
    Web,
}

impl ReferenceKind {
    const ALL: [(ReferenceKind, &'static str); 10] = [
        (ReferenceKind::Conference, "conference"),
        (ReferenceKind::Journal, "journal"),
        (ReferenceKind::Preprint, "preprint"),
        (ReferenceKind::Book, "book"),
        (ReferenceKind::Chapter, "chapter"),
        (ReferenceKind::Thesis, "thesis"),
        (ReferenceKind::Report, "report"),
        (ReferenceKind::Dataset, "dataset"),
        (ReferenceKind::Software, "software"),
        (ReferenceKind::Web, "web"),
    ];

    fn as_str(self) -> &'static str {
        let own = Self::ALL.iter().find(|(kind, _)| *kind == self);
        own.map(|(_, name)| *name).expect("every kind has a name")
    }

    fn parse(value: &str) -> Result<Self, CoreError> {
        let own = Self::ALL.iter().find(|(_, name)| *name == value);
        own.map(|(kind, _)| *kind)
            .ok_or_else(|| CoreError::Store(format!("unknown reference kind {value:?}")))
    }

    /// The kind of a work by its type in OpenAlex and by that of the place it was published in.
    /// None for types that say neither, such as errata.
    fn of_work(work_type: &str, source_type: Option<&str>) -> Option<ReferenceKind> {
        Some(match work_type {
            "conference-paper" | "conference-abstract" => ReferenceKind::Conference,
            "preprint" => ReferenceKind::Preprint,
            "book" => ReferenceKind::Book,
            "book-chapter" | "reference-entry" => ReferenceKind::Chapter,
            "dissertation" => ReferenceKind::Thesis,
            "report" | "standard" => ReferenceKind::Report,
            "dataset" => ReferenceKind::Dataset,
            "software" => ReferenceKind::Software,
            "article" | "review" | "letter" | "editorial" | "data-paper" | "software-paper" => {
                match source_type? {
                    "conference" => ReferenceKind::Conference,
                    "journal" => ReferenceKind::Journal,
                    "repository" => ReferenceKind::Preprint,
                    _ => return None,
                }
            }
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectReference {
    pub id: String,
    pub project_id: String,
    pub paper_key: String,
    pub title: String,
    pub authors: Vec<Author>,
    pub year: Option<i32>,
    pub openalex_id: Option<String>,
    pub doi: Option<String>,
    /// As printed when that is a conference, a journal or a preprint, else from the work. None when
    /// neither tells it.
    pub kind: Option<ReferenceKind>,
    /// The conference, journal or publisher, from where the kind is.
    pub venue: Option<String>,
    /// What the venue is called in short, when that is known.
    pub venue_short: Option<String>,
    /// As printed.
    pub url: Option<String>,
    /// Title, authors and year were read from the text of the entry. Without a work and without
    /// this the title is the whole text.
    pub is_parsed: bool,
    /// The notation as typed or seeded, e.g. `3, 5, 9-10, -2, 14-`.
    pub page_notation: String,
    pub origin: ReferenceOrigin,
    pub is_hidden: bool,
    /// The bibliography ordinal this row was seeded from; `None` for a user-added row.
    pub source_ordinal: Option<i32>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewReference {
    pub project_id: String,
    pub paper_key: String,
    pub title: String,
    #[serde(default)]
    pub authors: Vec<Author>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub openalex_id: Option<String>,
    #[serde(default)]
    pub doi: Option<String>,
    #[serde(default)]
    pub page_notation: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceEdit {
    pub title: String,
    pub authors: Vec<Author>,
    pub year: Option<i32>,
    pub openalex_id: Option<String>,
    pub doi: Option<String>,
}

pub mod notation {
    //! Page notation: single pages (`3, 5`), ranges (`9-10`), open-start (`-5`: from the
    //! first page to 5) and open-end (`14-`: from 14 to the last page).

    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Token {
        Single(i32),
        Range(i32, i32),
        OpenStart(i32),
        OpenEnd(i32),
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "snake_case")]
    pub enum NotationError {
        Malformed,
        OutOfRange,
        ReversedRange,
        Duplicate,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    pub struct NotationCheck {
        pub ok: bool,
        pub error: Option<NotationError>,
        pub message: Option<String>,
        /// The notation sorted ascending, when it parses.
        pub display: Option<String>,
    }

    fn parse_piece(piece: &str) -> Option<Token> {
        let all_digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit());
        if all_digits(piece) {
            return piece.parse().ok().map(Token::Single);
        }
        if let Some(end) = piece.strip_prefix('-') {
            return all_digits(end)
                .then(|| end.parse().ok().map(Token::OpenStart))
                .flatten();
        }
        if let Some(start) = piece.strip_suffix('-') {
            return all_digits(start)
                .then(|| start.parse().ok().map(Token::OpenEnd))
                .flatten();
        }
        let (a, b) = piece.split_once('-')?;
        if all_digits(a) && all_digits(b) {
            return Some(Token::Range(a.parse().ok()?, b.parse().ok()?));
        }
        None
    }

    /// `None` when malformed. An empty notation parses to no tokens.
    pub fn parse(raw: &str) -> Option<Vec<Token>> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Some(Vec::new());
        }
        trimmed.split(',').map(|p| parse_piece(p.trim())).collect()
    }

    fn interval(token: Token, page_count: i32) -> (i32, i32) {
        match token {
            Token::Single(p) => (p, p),
            Token::Range(a, b) => (a, b),
            Token::OpenStart(b) => (1, b),
            Token::OpenEnd(a) => (a, page_count),
        }
    }

    pub fn includes_page(tokens: &[Token], page: i32, page_count: i32) -> bool {
        tokens.iter().any(|t| {
            let (lo, hi) = interval(*t, page_count);
            page >= lo && page <= hi
        })
    }

    /// The first page a notation names, for ordering; `None` for an empty or malformed one.
    pub fn first_page(raw: &str, page_count: i32) -> Option<i32> {
        let tokens = parse(raw)?;
        tokens.iter().map(|t| interval(*t, page_count).0).min()
    }

    fn sort_key(token: Token) -> i32 {
        match token {
            Token::Single(p) => p,
            Token::Range(a, _) => a,
            Token::OpenStart(_) => 1,
            Token::OpenEnd(a) => a,
        }
    }

    fn serialize(token: Token) -> String {
        match token {
            Token::Single(p) => p.to_string(),
            Token::Range(a, b) => format!("{a}-{b}"),
            Token::OpenStart(b) => format!("-{b}"),
            Token::OpenEnd(a) => format!("{a}-"),
        }
    }

    /// The notation with its pieces sorted ascending; a malformed one comes back as typed.
    pub fn display(raw: &str) -> String {
        match parse(raw) {
            Some(mut tokens) => {
                tokens.sort_by_key(|t| sort_key(*t));
                tokens
                    .into_iter()
                    .map(serialize)
                    .collect::<Vec<_>>()
                    .join(", ")
            }
            None => raw.to_owned(),
        }
    }

    pub fn validate(raw: &str, page_count: i32) -> NotationCheck {
        let fail = |error: NotationError, message: String| NotationCheck {
            ok: false,
            error: Some(error),
            message: Some(message),
            display: None,
        };
        let Some(tokens) = parse(raw) else {
            return fail(
                NotationError::Malformed,
                "Enter pages like 3, 5, 9-10, -5, or 14-.".to_owned(),
            );
        };
        let in_bounds = |p: i32| p >= 1 && p <= page_count;
        for token in &tokens {
            let ok = match *token {
                Token::Single(p) | Token::OpenStart(p) | Token::OpenEnd(p) => in_bounds(p),
                Token::Range(a, b) => in_bounds(a) && in_bounds(b),
            };
            if !ok {
                return fail(
                    NotationError::OutOfRange,
                    format!("Pages must be between 1 and {page_count}."),
                );
            }
        }
        for token in &tokens {
            if let Token::Range(a, b) = *token {
                if a > b {
                    return fail(
                        NotationError::ReversedRange,
                        format!("{a}-{b} is a reversed range."),
                    );
                }
            }
        }
        let mut intervals: Vec<(i32, i32)> =
            tokens.iter().map(|t| interval(*t, page_count)).collect();
        intervals.sort();
        let mut max_hi = i32::MIN;
        for (lo, hi) in intervals {
            if lo <= max_hi {
                return fail(
                    NotationError::Duplicate,
                    "A page is listed more than once.".to_owned(),
                );
            }
            max_hi = max_hi.max(hi);
        }
        NotationCheck {
            ok: true,
            error: None,
            message: None,
            display: Some(display(raw)),
        }
    }
}

const COLUMNS: &str = "id, project_id, paper_key, title, authors, year, openalex_id, doi, kind, venue, url, is_parsed, page_notation, origin, is_hidden, source_ordinal, created_at, updated_at";

/// Every column, and what the kept works say of kind and venue.
const REFERENCES: &str = "SELECT r.*, json_extract(w.payload, '$.type') AS work_type, \
     json_extract(w.payload, '$.primary_location.source.type') AS source_type, \
     json_extract(w.payload, '$.primary_location.source.display_name') AS source_name \
     FROM project_references r LEFT JOIN openalex_works w ON w.openalex_id = r.openalex_id";

/// What a reference is and where it was published. What is printed goes first, as many papers of
/// conferences are in OpenAlex only as the preprint.
fn published(
    printed: Option<ReferenceKind>,
    printed_venue: Option<String>,
    of_work: Option<ReferenceKind>,
    source: Option<String>,
) -> (Option<ReferenceKind>, Option<String>) {
    use ReferenceKind::{Conference, Journal, Preprint};
    match (printed, printed_venue, of_work) {
        (Some(Conference | Journal), Some(venue), _) => (printed, Some(venue)),
        (Some(Preprint), _, _) => (printed, source.filter(|_| of_work == Some(Preprint))),
        // The text names a place and does not tell what it is.
        (None, Some(venue), None | Some(Preprint)) => (None, Some(venue)),
        (_, venue, _) => (of_work.or(printed), source.or(venue)),
    }
}

fn reference_from(row: &SqliteRow) -> Result<ProjectReference, CoreError> {
    let printed: Option<&str> = row.try_get("kind")?;
    let printed = printed.map(ReferenceKind::parse).transpose()?;
    let work_type: Option<&str> = row.try_get("work_type")?;
    let source_type: Option<&str> = row.try_get("source_type")?;
    let source_name: Option<String> = row.try_get("source_name")?;
    let of_work = work_type.and_then(|work| ReferenceKind::of_work(work, source_type));
    let (kind, venue) = published(printed, row.try_get("venue")?, of_work, source_name);
    Ok(ProjectReference {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        paper_key: row.try_get("paper_key")?,
        title: row.try_get("title")?,
        authors: serde_json::from_str(&row.try_get::<String, _>("authors")?).unwrap_or_default(),
        year: row.try_get::<Option<i64>, _>("year")?.map(|y| y as i32),
        openalex_id: row.try_get("openalex_id")?,
        doi: row.try_get("doi")?,
        kind,
        venue_short: venue.as_deref().and_then(venues::short_name),
        venue,
        url: row.try_get("url")?,
        is_parsed: row.try_get("is_parsed")?,
        page_notation: row.try_get("page_notation")?,
        origin: ReferenceOrigin::parse(&row.try_get::<String, _>("origin")?)?,
        is_hidden: row.try_get::<i64, _>("is_hidden")? == 1,
        source_ordinal: row
            .try_get::<Option<i64>, _>("source_ordinal")?
            .map(|o| o as i32),
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

pub struct References<'a> {
    core: &'a Core,
}

impl Core {
    pub fn references(&self) -> References<'_> {
        References { core: self }
    }
}

impl References<'_> {
    pub async fn list(
        &self,
        project_id: &str,
        paper_key: &str,
    ) -> Result<Vec<ProjectReference>, CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        let rows = sqlx::query(AssertSqlSafe(format!(
            "{REFERENCES} WHERE r.project_id = ? AND r.paper_key = ? ORDER BY r.created_at, r.rowid"
        )))
        .bind(project_id)
        .bind(paper_key)
        .fetch_all(library.store.pool())
        .await?;
        rows.iter().map(reference_from).collect()
    }

    /// What some project's list says about a work, whether or not its PDF is held.
    pub async fn about(&self, openalex_id: &str) -> Result<Option<ProjectReference>, CoreError> {
        self.one("r.openalex_id", openalex_id).await
    }

    /// The row changed last of those with a value in a column.
    async fn one(&self, column: &str, value: &str) -> Result<Option<ProjectReference>, CoreError> {
        let library = self.core.library()?;
        let row = sqlx::query(AssertSqlSafe(format!(
            "{REFERENCES} WHERE {column} = ? ORDER BY r.updated_at DESC LIMIT 1"
        )))
        .bind(value)
        .fetch_optional(library.store.pool())
        .await?;
        row.as_ref().map(reference_from).transpose()
    }

    /// The references cited on `page`, hidden ones excluded, in order of first appearance.
    pub async fn for_page(
        &self,
        project_id: &str,
        paper_key: &str,
        page: i32,
        page_count: i32,
    ) -> Result<Vec<ProjectReference>, CoreError> {
        let rows = self.list(project_id, paper_key).await?;
        let mut matched: Vec<(i32, usize, ProjectReference)> = rows
            .into_iter()
            .enumerate()
            .filter(|(_, r)| !r.is_hidden)
            .filter(|(_, r)| {
                notation::parse(&r.page_notation)
                    .map(|tokens| notation::includes_page(&tokens, page, page_count))
                    .unwrap_or(false)
            })
            .map(|(i, r)| {
                (
                    notation::first_page(&r.page_notation, page_count).unwrap_or(i32::MAX),
                    i,
                    r,
                )
            })
            .collect();
        matched.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.2.created_at.cmp(&b.2.created_at))
                .then(a.1.cmp(&b.1))
        });
        Ok(matched.into_iter().map(|(_, _, r)| r).collect())
    }

    /// After a bibliography resolves, seeded rows that still lack a Work ID take the resolved
    /// title, authors, year and id of the entry with the same ordinal. Rows the user edited
    /// (`origin = user`) and rows already resolved are left alone.
    pub(crate) async fn apply_resolution(
        &self,
        paper_key: &str,
        bibliography: &[Reference],
    ) -> Result<usize, CoreError> {
        let library = self.core.library()?;
        let mut changed = 0usize;
        let mut tx = library.store.begin().await?;
        for reference in bibliography {
            let Some(cited) = &reference.cited else {
                continue;
            };
            let title = cited.title.as_ref().unwrap_or(&reference.raw_string);
            let rows = sqlx::query(
                "UPDATE project_references SET openalex_id = ?, title = ?, authors = ?, year = ?, doi = ?, is_parsed = 0, origin = 'openalex', updated_at = ? \
                 WHERE paper_key = ? AND source_ordinal = ? AND openalex_id IS NULL AND origin = 'pdf'",
            )
            .bind(&cited.openalex_id)
            .bind(title)
            .bind(serde_json::to_string(&cited.authors)?)
            .bind(cited.year)
            .bind(&reference.doi)
            .bind(now())
            .bind(paper_key)
            .bind(reference.ordinal as i64)
            .execute(&mut *tx)
            .await?
            .rows_affected();
            changed += rows as usize;
        }
        tx.commit().await?;
        Ok(changed)
    }

    pub async fn add(&self, input: NewReference) -> Result<ProjectReference, CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let stamp = now();
        let reference = ProjectReference {
            id: new_id(),
            project_id: input.project_id,
            paper_key: keys.now(&input.paper_key).to_owned(),
            title: input.title,
            authors: input.authors,
            year: input.year,
            openalex_id: input.openalex_id,
            doi: input.doi,
            kind: None,
            venue: None,
            venue_short: None,
            url: None,
            is_parsed: false,
            page_notation: input.page_notation,
            origin: ReferenceOrigin::User,
            is_hidden: false,
            source_ordinal: None,
            created_at: stamp.clone(),
            updated_at: stamp,
        };
        let mut tx = library.store.begin().await?;
        insert(&mut tx, &reference).await?;
        tx.commit().await?;
        Ok(self.one("r.id", &reference.id).await?.unwrap_or(reference))
    }

    pub async fn edit(&self, id: &str, edit: ReferenceEdit) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query(
            "UPDATE project_references SET title = ?, authors = ?, year = ?, openalex_id = ?, doi = ?, is_parsed = 0, origin = 'user', updated_at = ? WHERE id = ?",
        )
        .bind(edit.title)
        .bind(serde_json::to_string(&edit.authors)?)
        .bind(edit.year.map(|y| y as i64))
        .bind(edit.openalex_id)
        .bind(edit.doi)
        .bind(now())
        .bind(id)
        .execute(library.store.pool())
        .await?;
        Ok(())
    }

    pub async fn set_page_notation(
        &self,
        id: &str,
        page_notation: &str,
        page_count: i32,
    ) -> Result<(), CoreError> {
        let check = notation::validate(page_notation, page_count);
        if !check.ok {
            return Err(CoreError::InvalidInput(check.message.unwrap_or_default()));
        }
        let library = self.core.library()?;
        sqlx::query("UPDATE project_references SET page_notation = ?, origin = 'user', updated_at = ? WHERE id = ?")
            .bind(page_notation.trim())
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub fn check_notation(&self, page_notation: &str, page_count: i32) -> notation::NotationCheck {
        notation::validate(page_notation, page_count)
    }

    pub async fn set_hidden(&self, id: &str, hidden: bool) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("UPDATE project_references SET is_hidden = ?, updated_at = ? WHERE id = ?")
            .bind(hidden as i64)
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn delete(&self, id: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("DELETE FROM project_references WHERE id = ?")
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }
}

async fn has_rows(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    project_id: &str,
    paper_key: &str,
) -> Result<bool, CoreError> {
    Ok(sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM project_references WHERE project_id = ? AND paper_key = ?)",
    )
    .bind(project_id)
    .bind(paper_key)
    .fetch_one(&mut **tx)
    .await?)
}

/// Fills a project's list for a paper with works, which stand on no page. A list that already has
/// rows is kept.
pub(crate) async fn seed_works(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    project_id: &str,
    paper_key: &str,
    works: &[Work],
) -> Result<(), CoreError> {
    if has_rows(tx, project_id, paper_key).await? {
        return Ok(());
    }
    let stamp = now();
    for work in works {
        let row = ProjectReference {
            id: new_id(),
            project_id: project_id.to_owned(),
            paper_key: paper_key.to_owned(),
            title: work
                .resolved_title()
                .unwrap_or(work.openalex_id())
                .to_owned(),
            authors: work.authors(),
            year: work.publication_year,
            openalex_id: Some(work.openalex_id().to_owned()),
            doi: work.normalized_doi(),
            kind: None,
            venue: None,
            venue_short: None,
            url: None,
            is_parsed: false,
            page_notation: String::new(),
            origin: ReferenceOrigin::Openalex,
            is_hidden: false,
            source_ordinal: None,
            created_at: stamp.clone(),
            updated_at: stamp.clone(),
        };
        insert(tx, &row).await?;
    }
    Ok(())
}

async fn insert(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    r: &ProjectReference,
) -> Result<(), CoreError> {
    sqlx::query(AssertSqlSafe(format!(
        "INSERT INTO project_references ({COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )))
    .bind(&r.id)
    .bind(&r.project_id)
    .bind(&r.paper_key)
    .bind(&r.title)
    .bind(serde_json::to_string(&r.authors)?)
    .bind(r.year.map(|y| y as i64))
    .bind(&r.openalex_id)
    .bind(&r.doi)
    .bind(r.kind.map(ReferenceKind::as_str))
    .bind(&r.venue)
    .bind(&r.url)
    .bind(r.is_parsed)
    .bind(&r.page_notation)
    .bind(r.origin.as_str())
    .bind(r.is_hidden as i64)
    .bind(r.source_ordinal.map(|o| o as i64))
    .bind(&r.created_at)
    .bind(&r.updated_at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Fills the still empty lists of the projects that have a paper in a tab.
pub(crate) async fn seed_open_projects(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    paper_key: &str,
    outputs: &ExtractionOutputs,
) -> Result<(), CoreError> {
    let projects: Vec<String> =
        sqlx::query_scalar("SELECT project_id FROM project_tabs WHERE paper_key = ?")
            .bind(paper_key)
            .fetch_all(&mut **tx)
            .await?;
    for project in projects {
        seed(tx, &project, paper_key, outputs).await?;
    }
    Ok(())
}

/// Puts what the text of the entries says into the rows seeded from them, title, authors and year
/// only where no work is known. Rows the user edited stay.
pub(crate) async fn fill_parsed(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    paper_key: &str,
    bibliography: &[Reference],
) -> Result<(), CoreError> {
    for entry in bibliography {
        let Some(parsed) = &entry.parsed else {
            continue;
        };
        sqlx::query(
            "UPDATE project_references SET kind = ?, venue = ?, url = ? \
             WHERE paper_key = ? AND source_ordinal = ? AND origin != 'user'",
        )
        .bind(parsed.kind.map(ReferenceKind::as_str))
        .bind(&parsed.venue)
        .bind(&parsed.url)
        .bind(paper_key)
        .bind(entry.ordinal as i64)
        .execute(&mut **tx)
        .await?;
        sqlx::query(
            "UPDATE project_references SET title = ?, authors = ?, year = ?, is_parsed = 1 \
             WHERE paper_key = ? AND source_ordinal = ? AND openalex_id IS NULL AND origin = 'pdf'",
        )
        .bind(&parsed.title)
        .bind(serde_json::to_string(&parsed.authors)?)
        .bind(parsed.year)
        .bind(paper_key)
        .bind(entry.ordinal as i64)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// Fills a project's list for a paper with what its PDF cites: one row for each entry, in the order
/// they are first cited, those never cited last. A list that already has rows is kept.
pub(crate) async fn seed(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    project_id: &str,
    paper_key: &str,
    outputs: &ExtractionOutputs,
) -> Result<(), CoreError> {
    if has_rows(tx, project_id, paper_key).await? {
        return Ok(());
    }
    let mut cited_on: HashMap<i32, (i32, BTreeSet<i32>)> = HashMap::new();
    for location in &outputs.citation_locations {
        cited_on
            .entry(location.reference_ordinal)
            .or_insert((location.sequence, BTreeSet::new()))
            .1
            .insert(location.page);
    }
    let mut entries: Vec<&Reference> = outputs.bibliography.iter().collect();
    entries.sort_by_key(|entry| {
        cited_on
            .get(&entry.ordinal)
            .map_or(i32::MAX, |(first, _)| *first)
    });
    let stamp = now();
    for entry in entries {
        let work = entry.cited.as_ref();
        let parsed = entry.parsed.as_ref();
        let pages = cited_on.get(&entry.ordinal).map(|(_, pages)| pages);
        let row = ProjectReference {
            id: new_id(),
            project_id: project_id.to_owned(),
            paper_key: paper_key.to_owned(),
            title: match (work, parsed) {
                (Some(work), _) => work.title.as_ref(),
                (None, parsed) => parsed.map(|parsed| &parsed.title),
            }
            .unwrap_or(&entry.raw_string)
            .clone(),
            authors: match (work, parsed) {
                (Some(work), _) => work.authors.clone(),
                (None, parsed) => parsed.map(|p| p.authors.clone()).unwrap_or_default(),
            },
            year: match work {
                Some(work) => work.year,
                None => parsed.and_then(|parsed| parsed.year),
            },
            openalex_id: work.map(|work| work.openalex_id.clone()),
            doi: entry.doi.clone(),
            kind: parsed.and_then(|parsed| parsed.kind),
            venue: parsed.and_then(|parsed| parsed.venue.clone()),
            venue_short: None,
            url: parsed.and_then(|parsed| parsed.url.clone()),
            is_parsed: work.is_none() && parsed.is_some(),
            page_notation: pages
                .into_iter()
                .flatten()
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(", "),
            origin: match work {
                Some(_) => ReferenceOrigin::Openalex,
                None => ReferenceOrigin::Pdf,
            },
            is_hidden: false,
            source_ordinal: Some(entry.ordinal),
            created_at: stamp.clone(),
            updated_at: stamp.clone(),
        };
        insert(tx, &row).await?;
    }
    Ok(())
}
