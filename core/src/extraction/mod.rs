//! What a PDF holds beyond its pages: the works it cites, its outline and its figures. Read from
//! the file once and kept; finding out which work each entry is belongs to `openalex`.

pub(crate) mod entries;
pub mod figures;
mod floats;
mod list;
mod marks;
pub(crate) mod structure;
pub(crate) mod style;
mod titles;

use crate::error::CoreError;
use crate::facade::Core;
use crate::find::page_text;
use crate::geometry::{union_bounds, Bounds};
use crate::identifiers;
use crate::openalex::resolver::squashed;
use crate::pdf::engine::{with_document, with_same_document};
use crate::pdf::text::{page_text_lines, Glyph, TextLine, TextPages};
use crate::pdf::unfinished::reading;
use crate::references::{self, Author};
use crate::util::now;
use entries::Entry;
pub(crate) use floats::caption_on;
use marks::Mark;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use std::path::PathBuf;
use structure::{Bookmark, CitationLink, Structure, WebLink};
use style::Style;

pub use figures::Figure;
pub use style::ParsedEntry;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CitationBox {
    pub page: i32,
    pub bounds: Bounds,
}

/// One citation in the text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CitationLocation {
    pub reference_ordinal: i32,
    /// Where it starts.
    pub page: i32,
    /// Position among the document's citations.
    pub sequence: i32,
    /// Several when its author and its year are links of their own, or when it goes on in the next
    /// line, column or page. The 4 of a printed "[3-5]" has no ink of its own but the whole range.
    #[serde(default)]
    pub boxes: Vec<CitationBox>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitedWork {
    pub openalex_id: String,
    pub title: Option<String>,
    pub authors: Vec<Author>,
    pub year: Option<i32>,
}

/// One bibliography entry, and the work it is once that is known.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reference {
    /// Position in the bibliography and the join key for citation locations.
    pub ordinal: i32,
    pub raw_string: String,
    pub doi: Option<String>,
    pub arxiv_id: Option<String>,
    pub cited: Option<CitedWork>,
    /// What the text says, when it is set in the style of its list.
    #[serde(default)]
    pub parsed: Option<ParsedEntry>,
    /// Its title was searched for, which costs and is done once.
    #[serde(default)]
    pub is_searched: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub title: String,
    /// Depth in the outline, 0 for the outermost.
    pub level: i32,
    pub page: i32,
    /// Where on the page it starts, in points from the top.
    pub y: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkKind {
    Figure,
    Table,
    Equation,
    Algorithm,
}

/// A place in the document, `y` in points from the top of the page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LinkTarget {
    pub page: i32,
    pub y: f64,
}

/// A link in the text to something the document numbers. One that is broken over two lines is two.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentLink {
    pub kind: LinkKind,
    pub page: i32,
    pub bounds: Bounds,
    /// What stands there, such as "3" or "Figure 3". Two figures side by side can have one place.
    #[serde(default)]
    pub printed: String,
    /// Where the figure, table, equation or algorithm starts.
    pub target: LinkTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloatKind {
    Figure,
    Table,
}

/// A figure or table with a caption.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Float {
    pub kind: FloatKind,
    /// As it is printed, such as `Figure 3`.
    pub label: String,
    /// The rest of the first line of the caption. Nothing in a PDF says where a caption ends.
    pub start: String,
    pub target: LinkTarget,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExtractionOutputs {
    pub bibliography: Vec<Reference>,
    pub citation_locations: Vec<CitationLocation>,
    pub sections: Vec<Section>,
    pub figures: Vec<Figure>,
    pub links: Vec<DocumentLink>,
    pub floats: Vec<Float>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolutionState {
    NotAttempted,
    /// Stopped by an exhausted budget or a network fault; a later open goes on.
    Interrupted,
    /// Every source was asked; entries still without a work stay so.
    Completed,
}

impl ResolutionState {
    fn as_str(self) -> &'static str {
        match self {
            ResolutionState::NotAttempted => "not_attempted",
            ResolutionState::Interrupted => "interrupted",
            ResolutionState::Completed => "completed",
        }
    }

    fn parse(value: &str) -> Result<ResolutionState, CoreError> {
        [
            ResolutionState::NotAttempted,
            ResolutionState::Interrupted,
            ResolutionState::Completed,
        ]
        .into_iter()
        .find(|state| state.as_str() == value)
        .ok_or_else(|| CoreError::Store(format!("unknown resolution state {value:?}")))
    }
}

/// Which services an attempt to identify the entries got through.
pub(crate) enum Asked {
    OpenAlex,
    SemanticScholarToo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractionView {
    pub outputs: ExtractionOutputs,
    /// Why the file's structure could not be read. Its pages may still display.
    pub error: Option<String>,
    pub resolution: ResolutionState,
    /// Why the works of the entries are not all known, `no_key` while OpenAlex has none.
    pub resolution_error_code: Option<String>,
    /// Something about the entries can still be asked of a service the user has a key for.
    pub needs_resolution: bool,
}

/// Raised when a PDF is read differently, so that what is kept of it is read again.
const READER: i64 = 16;

pub struct Extraction<'a> {
    core: &'a Core,
}

impl Core {
    pub fn extraction(&self) -> Extraction<'_> {
        Extraction { core: self }
    }
}

impl Extraction<'_> {
    /// What is kept about a paper, read from its PDF now when nothing is or an older reader read it.
    pub async fn view(&self, paper_key: &str) -> Result<ExtractionView, CoreError> {
        let library = self.core.library()?;
        if let Ok(path) = library
            .layout
            .require_held(library.keys.read().await.now(paper_key))
        {
            self.core.unfinished().forget(&path)?;
        }
        let extracting = self
            .core
            .extracting(library.keys.read().await.now(paper_key));
        let _once = extracting.lock().await;
        let paper_key = &library.keys.read().await.now(paper_key).to_owned();
        let is_current = self.is_current(paper_key).await?;
        let kept = self.stored(paper_key).await?;
        let (kept, path) = match (kept, library.layout.require_held(paper_key)) {
            (Some(view), _) if is_current => return Ok(view),
            (Some(view), Err(_)) => return Ok(view),
            (kept, path) => (kept, path?),
        };
        let file = self.core.find().file_of(paper_key).await?;
        let (mut outputs, texts) = match read_pdf(path).await {
            Ok(read) => read,
            Err(e) => {
                if let Some(view) = kept {
                    return Ok(view);
                }
                return Ok(ExtractionView {
                    outputs: ExtractionOutputs::default(),
                    error: Some(e.to_string()),
                    resolution: ResolutionState::NotAttempted,
                    resolution_error_code: None,
                    needs_resolution: false,
                });
            }
        };
        // The search needs the same text and would read the whole PDF again.
        self.core.find().keep(&file, texts).await?;
        for known in kept.into_iter().flat_map(|view| view.outputs.bibliography) {
            let text = squashed(&known.raw_string);
            let same = |entry: &&mut Reference| squashed(&entry.raw_string) == text;
            if let Some(entry) = outputs.bibliography.iter_mut().find(same) {
                *entry = Reference {
                    ordinal: entry.ordinal,
                    raw_string: std::mem::take(&mut entry.raw_string),
                    // What is read differently is worth another search.
                    is_searched: known.is_searched
                        && (known.cited.is_some() || known.parsed == entry.parsed),
                    parsed: entry.parsed.take(),
                    ..known
                };
            }
        }
        let mut tx = library.store.begin().await?;
        // Two opens can overlap; the row that is there may already carry resolved works.
        sqlx::query(
            "INSERT INTO extractions (paper_key, bibliography, citation_locations, sections, figures, links, floats, resolution, updated_at, reader) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT(paper_key) DO UPDATE SET \
             bibliography = excluded.bibliography, citation_locations = excluded.citation_locations, \
             sections = excluded.sections, figures = excluded.figures, links = excluded.links, floats = excluded.floats, \
             updated_at = excluded.updated_at, reader = excluded.reader WHERE reader < excluded.reader",
        )
        .bind(paper_key)
        .bind(serde_json::to_string(&outputs.bibliography)?)
        .bind(serde_json::to_string(&outputs.citation_locations)?)
        .bind(serde_json::to_string(&outputs.sections)?)
        .bind(serde_json::to_string(&outputs.figures)?)
        .bind(serde_json::to_string(&outputs.links)?)
        .bind(serde_json::to_string(&outputs.floats)?)
        .bind(ResolutionState::NotAttempted.as_str())
        .bind(now())
        .bind(READER)
        .execute(&mut *tx)
        .await?;
        references::seed_open_projects(&mut tx, paper_key, &outputs).await?;
        references::fill_parsed(&mut tx, paper_key, &outputs.bibliography).await?;
        tx.commit().await?;
        self.stored(paper_key)
            .await?
            .ok_or_else(|| CoreError::Store(format!("the extraction of {paper_key} was not kept")))
    }

    /// The sections of [`Self::view`], read from the PDF without the rest, which takes far longer.
    pub async fn contents(&self, paper_key: &str) -> Result<Vec<Section>, CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let path = library.layout.require_held(keys.now(paper_key))?;
        let file = path.clone();
        let bookmarks = tokio::task::spawn_blocking(move || structure::read_bookmarks(&file))
            .await
            .map_err(|e| CoreError::Pdf(format!("the PDF task failed: {e}")))??;
        let mut out = Vec::with_capacity(bookmarks.len());
        for bookmark in bookmarks {
            let page = bookmark.place.page;
            let lines = match titles::has_label(&bookmark.title) {
                true => {
                    with_document(path.clone(), move |document| {
                        page_text_lines(document, page)
                    })
                    .await?
                }
                false => Vec::new(),
            };
            out.push(section(&lines, bookmark));
        }
        Ok(out)
    }

    pub(crate) async fn is_current(&self, paper_key: &str) -> Result<bool, CoreError> {
        let reader: Option<i64> =
            sqlx::query_scalar("SELECT reader FROM extractions WHERE paper_key = ?")
                .bind(paper_key)
                .fetch_optional(self.core.library()?.store.pool())
                .await?;
        Ok(reader == Some(READER))
    }

    pub(crate) async fn stored(
        &self,
        paper_key: &str,
    ) -> Result<Option<ExtractionView>, CoreError> {
        let library = self.core.library()?;
        let Some(row) = sqlx::query(
            "SELECT bibliography, citation_locations, sections, figures, links, floats, resolution, resolution_error_code, semantic_scholar_asked FROM extractions WHERE paper_key = ?",
        )
        .bind(paper_key)
        .fetch_optional(library.store.pool())
        .await?
        else {
            return Ok(None);
        };
        let has_untyped_works = self.core.openalex().has_untyped_works(paper_key).await?;
        let bibliography: Vec<Reference> = serde_json::from_str(row.try_get("bibliography")?)?;
        let resolution = ResolutionState::parse(row.try_get("resolution")?)?;
        let mut open = bibliography
            .iter()
            .filter(|entry| entry.cited.is_none())
            .peekable();
        let is_open = open.peek().is_some();
        let is_unsearched = open.any(|entry| !entry.is_searched);
        let keys = self.core.credentials();
        let has_key = keys.openalex_key_status().configured;
        let can_go_on = has_untyped_works
            || is_open
                && (resolution != ResolutionState::Completed
                    || is_unsearched
                    || (!row.try_get::<bool, _>("semantic_scholar_asked")?
                        && keys.semantic_scholar_key_status().configured));
        let resolution_error_code = match can_go_on && !has_key {
            true => Some(CoreError::NoKey.code().to_owned()),
            false => row.try_get("resolution_error_code")?,
        };
        Ok(Some(ExtractionView {
            outputs: ExtractionOutputs {
                bibliography,
                citation_locations: serde_json::from_str(row.try_get("citation_locations")?)?,
                sections: serde_json::from_str(row.try_get("sections")?)?,
                figures: serde_json::from_str(row.try_get("figures")?)?,
                links: serde_json::from_str(row.try_get("links")?)?,
                floats: serde_json::from_str(row.try_get("floats")?)?,
            },
            error: None,
            resolution,
            resolution_error_code,
            needs_resolution: can_go_on && has_key,
        }))
    }

    /// The papers whose list Semantic Scholar can still help with, or that are not read yet.
    pub(crate) async fn not_asked_of_semantic_scholar(&self) -> Result<Vec<String>, CoreError> {
        Ok(sqlx::query_scalar(
            "SELECT p.paper_key FROM local_papers p LEFT JOIN extractions e USING (paper_key) \
             WHERE e.paper_key IS NULL OR e.semantic_scholar_asked = 0 AND EXISTS \
             (SELECT 1 FROM json_each(e.bibliography) WHERE json_extract(value, '$.cited') IS NULL)",
        )
        .fetch_all(self.core.library()?.store.pool())
        .await?)
    }

    pub(crate) async fn write_found(
        &self,
        paper_key: &str,
        bibliography: &[Reference],
    ) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("UPDATE extractions SET bibliography = ?, updated_at = ? WHERE paper_key = ?")
            .bind(serde_json::to_string(bibliography)?)
            .bind(now())
            .bind(paper_key)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub(crate) async fn write_resolution(
        &self,
        paper_key: &str,
        bibliography: &[Reference],
        outcome: &Result<Asked, CoreError>,
    ) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let state = match outcome {
            Ok(_) => ResolutionState::Completed,
            Err(_) => ResolutionState::Interrupted,
        };
        sqlx::query(
            "UPDATE extractions SET bibliography = ?, resolution = ?, resolution_error_code = ?, semantic_scholar_asked = ?, updated_at = ? WHERE paper_key = ?",
        )
        .bind(serde_json::to_string(bibliography)?)
        .bind(state.as_str())
        .bind(outcome.as_ref().err().map(CoreError::code))
        .bind(matches!(outcome, Ok(Asked::SemanticScholarToo)))
        .bind(now())
        .bind(paper_key)
        .execute(library.store.pool())
        .await?;
        Ok(())
    }
}

/// Fills the list of a project that has just got a paper with what was read from it. When it was
/// not read yet, [`Extraction::view`] fills the list.
pub(crate) async fn seed_if_read(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    project_id: &str,
    paper_key: &str,
) -> Result<(), CoreError> {
    let Some(row) = sqlx::query(
        "SELECT bibliography, citation_locations FROM extractions WHERE paper_key = ? AND reader = ?",
    )
    .bind(paper_key)
    .bind(READER)
    .fetch_optional(&mut **tx)
    .await?
    else {
        return Ok(());
    };
    let outputs = ExtractionOutputs {
        bibliography: serde_json::from_str(row.try_get("bibliography")?)?,
        citation_locations: serde_json::from_str(row.try_get("citation_locations")?)?,
        ..Default::default()
    };
    references::seed(tx, project_id, paper_key, &outputs).await
}

/// What is read from a PDF, and the text of each page.
async fn read_pdf(path: PathBuf) -> Result<(ExtractionOutputs, Vec<String>), CoreError> {
    let failed = |e| CoreError::Pdf(format!("the PDF task failed: {e}"));
    let file = path.clone();
    let structure = tokio::task::spawn_blocking(move || reading(&file, || structure::read(&file)));
    let count = with_document(path.clone(), |document| Ok(document.pages().len())).await?;
    let mut pages = Vec::new();
    // One by one, so that a page on the screen is drawn in between.
    for page in 1..=count {
        let lines = with_same_document(path.clone(), move |document| {
            page_text_lines(document, page)
        });
        pages.push(lines.await?);
    }
    let structure = structure.await.map_err(failed)??;
    tokio::task::spawn_blocking(move || {
        let outputs = assemble(&TextPages::new(&pages), structure)?;
        Ok((outputs, pages.iter().map(|page| page_text(page)).collect()))
    })
    .await
    .map_err(failed)?
}

fn printed_in(lines: &[TextLine], bounds: &Bounds) -> String {
    let glyphs = lines.iter().flat_map(|line| &line.glyphs);
    let inside = glyphs.filter(|glyph| bounds.contains(glyph.bounds.center()));
    let printed: String = inside.map(|glyph| glyph.text).collect();
    printed.trim().to_owned()
}

fn reference(ordinal: i32, entry: &Entry, links: &[WebLink], style: Option<Style>) -> Reference {
    let own = || {
        links.iter().filter(|link| {
            entry
                .lines
                .iter()
                .any(|(page, line)| *page == link.page && line.contains(link.bounds.center()))
        })
    };
    let text = &entry.text;
    Reference {
        ordinal,
        doi: own()
            .find_map(|link| identifiers::find_doi(&link.uri))
            .or_else(|| identifiers::find_doi(text)),
        arxiv_id: own()
            .find_map(|link| identifiers::arxiv_id_from(&link.uri))
            .or_else(|| identifiers::find_arxiv_id(text)),
        raw_string: text.clone(),
        cited: None,
        parsed: style.and_then(|style| {
            let link = own().next().map(|link| link.uri.as_str());
            style
                .read(&entry.mended, link)
                .or_else(|| style::read_page(&entry.mended, link))
        }),
        is_searched: false,
    }
}

/// What stands between links in the reading order of the document.
struct Gaps<'a, 'd> {
    document: &'a TextPages<'d>,
}

impl Gaps<'_, '_> {
    /// The text from the end of one link to the start of the next, without running heads and page
    /// numbers. None when they do not follow each other on one page or over the end of it.
    fn between(&self, from: &CitationLink, to: &CitationLink) -> Result<Option<String>, CoreError> {
        let (page, pages);
        let glyphs: Vec<(i32, &Glyph)> = if from.page == to.page {
            page = self.document.lines(from.page)?;
            page.iter()
                .flat_map(|line| &line.glyphs)
                .map(|glyph| (from.page, glyph))
                .collect()
        } else if from.page + 1 == to.page {
            pages = entries::body_lines(self.document, from.page..=to.page)?;
            pages
                .iter()
                .flat_map(|(page, lines)| lines.iter().map(|line| (*page, *line)))
                .flat_map(|(page, line)| line.glyphs.iter().map(move |glyph| (page, glyph)))
                .collect()
        } else {
            return Ok(None);
        };
        let is_in = |link: &CitationLink, (page, glyph): &(i32, &Glyph)| {
            *page == link.page && link.bounds.contains(glyph.bounds.center())
        };
        // An accent can be drawn on its own, long after the letter it stands on.
        let is_letter = |(_, glyph): &(i32, &Glyph)| glyph.text.is_alphanumeric();
        let last = glyphs.iter().rposition(|g| is_letter(g) && is_in(from, g));
        let first = glyphs.iter().position(|g| is_letter(g) && is_in(to, g));
        Ok(match (last, first) {
            (Some(last), Some(first)) if last < first => Some(
                glyphs[last + 1..first]
                    .iter()
                    .filter(|g| !is_in(from, g) && !is_in(to, g))
                    .map(|(_, glyph)| glyph.text)
                    .collect(),
            ),
            _ => None,
        })
    }
}

/// Whether text between two numbers makes them a range, as in "[3-5]" and "[3]-[5]".
fn is_range(between: &str) -> bool {
    let between = between.trim_matches(|c: char| c.is_whitespace() || "[]".contains(c));
    let mut dashes = between.chars();
    dashes
        .next()
        .is_some_and(|c| "-\u{2010}\u{2011}\u{2012}\u{2013}\u{2014}\u{2212}".contains(c))
        && dashes.next().is_none()
}

/// What is printed from one link to the next, as one box when they are on one line.
fn span(from: &CitationLink, to: &CitationLink) -> Vec<CitationBox> {
    let (a, b) = (from.bounds, to.bounds);
    let is_on_one_line = from.page == to.page && a.x < b.x && a.y < b.y + b.h && b.y < a.y + a.h;
    if let Some(bounds) = union_bounds(&[a, b]).filter(|_| is_on_one_line) {
        let page = from.page;
        return vec![CitationBox { page, bounds }];
    }
    [from, to]
        .map(|link| CitationBox {
            page: link.page,
            bounds: link.bounds,
        })
        .to_vec()
}

/// Whether text between two links to one entry leaves them one citation, as in "Hu et al. (2021)".
fn joins(between: &str) -> bool {
    !between.contains(|c: char| c.is_alphanumeric() || ".?!".contains(c))
}

fn citation_locations(
    document: &TextPages<'_>,
    structure: &Structure,
    entries: &[Entry],
) -> Result<Vec<CitationLocation>, CoreError> {
    let ordinals: HashMap<&[u8], i32> = entries
        .iter()
        .zip(0..)
        .map(|(entry, ordinal)| (entry.target.as_slice(), ordinal))
        .collect();
    let is_numbered = entries.iter().all(|entry| {
        entry
            .text
            .trim_start_matches('[')
            .starts_with(|c: char| c.is_ascii_digit())
    });
    let gaps = Gaps { document };
    let mut out: Vec<CitationLocation> = Vec::new();
    let mut previous: Option<(i32, &CitationLink)> = None;
    for link in &structure.citations {
        let Some(ordinal) = ordinals.get(link.target.as_slice()).copied() else {
            continue;
        };
        let here = CitationBox {
            page: link.page,
            bounds: link.bounds,
        };
        if let Some((low, before)) = previous.replace((ordinal, link)) {
            if low == ordinal && gaps.between(before, link)?.is_some_and(|text| joins(&text)) {
                out.last_mut().expect("a citation").boxes.push(here);
                continue;
            }
            if is_numbered
                && low + 1 < ordinal
                && gaps
                    .between(before, link)?
                    .is_some_and(|text| is_range(&text))
            {
                for inside in low + 1..ordinal {
                    out.push(CitationLocation {
                        reference_ordinal: inside,
                        page: before.page,
                        sequence: out.len() as i32,
                        boxes: span(before, link),
                    });
                }
            }
        }
        out.push(CitationLocation {
            reference_ordinal: ordinal,
            page: link.page,
            sequence: out.len() as i32,
            boxes: vec![here],
        });
    }
    Ok(out)
}

/// The citations that are links and those that are only printed, in the order of the text.
fn in_order(
    document: &TextPages<'_>,
    mut all: Vec<CitationLocation>,
    printed: Vec<Mark>,
) -> Result<Vec<CitationLocation>, CoreError> {
    let is_at = |link: &CitationLocation, mark: &Mark| {
        link.boxes.iter().any(|link| {
            link.page == mark.page
                && mark.boxes.iter().any(|own| {
                    link.bounds.contains(own.center()) || own.contains(link.bounds.center())
                })
        })
    };
    // A link over a whole range leads to one entry of it, which is printed there too.
    let is_missing = |mark: &Mark| {
        all.iter().filter(|link| is_at(link, mark)).all(|link| {
            let mut there = printed.iter().filter(|other| is_at(link, other));
            link.reference_ordinal != mark.ordinal
                && there.any(|other| other.ordinal == link.reference_ordinal)
        })
    };
    let missing: Vec<bool> = printed.iter().map(is_missing).collect();
    let mut own = Vec::new();
    for (mark, is_missing) in printed.into_iter().zip(missing) {
        if is_missing {
            own.push(CitationLocation {
                reference_ordinal: mark.ordinal,
                page: mark.page,
                sequence: 0,
                boxes: mark
                    .boxes
                    .into_iter()
                    .map(|bounds| CitationBox {
                        page: mark.page,
                        bounds,
                    })
                    .collect(),
            });
        }
    }
    if own.is_empty() {
        return Ok(all);
    }
    all.extend(own);
    let mut placed = Vec::new();
    let mut before = (0, 0);
    for citation in all {
        if let Some(first) = citation.boxes.first() {
            let lines = document.lines(first.page)?;
            let mut glyphs = lines.iter().flat_map(|line| &line.glyphs);
            let is_in = |glyph: &Glyph| first.bounds.contains(glyph.bounds.center());
            before = (first.page, glyphs.position(is_in).unwrap_or(0));
        }
        placed.push((before, citation));
    }
    placed.sort_by_key(|(at, _)| *at);
    Ok(placed
        .into_iter()
        .zip(0..)
        .map(|((_, citation), sequence)| CitationLocation {
            sequence,
            ..citation
        })
        .collect())
}

fn section(lines: &[TextLine], bookmark: Bookmark) -> Section {
    let Bookmark {
        title,
        level,
        place,
    } = bookmark;
    Section {
        title: titles::printed(lines, title, place),
        level,
        page: place.page,
        y: place.y,
    }
}

fn assemble(
    document: &TextPages<'_>,
    mut structure: Structure,
) -> Result<ExtractionOutputs, CoreError> {
    let lists = list::all(document)?;
    let entries;
    (entries, structure.citations) = entries::read(document, &lists, &structure)?;
    let style = style::style_of(entries.iter().map(|entry| entry.mended.as_str()));
    let bibliography: Vec<Reference> = entries
        .iter()
        .zip(0..)
        .map(|(entry, ordinal)| reference(ordinal, entry, &structure.web_links, style))
        .collect();
    let linked = citation_locations(document, &structure, &entries)?;
    let parsed: Vec<Option<&ParsedEntry>> =
        bibliography.iter().map(|r| r.parsed.as_ref()).collect();
    let printed = match style {
        Some(_) => marks::read(document, &lists, &entries, &parsed)?,
        None => Vec::new(),
    };
    let floats = floats::read(document, &structure.places)?;
    Ok(ExtractionOutputs {
        citation_locations: in_order(document, linked, printed)?,
        bibliography,
        sections: structure
            .bookmarks
            .into_iter()
            .map(|bookmark| Ok(section(document.lines(bookmark.place.page)?, bookmark)))
            .collect::<Result<_, CoreError>>()?,
        figures: structure.figures,
        links: structure
            .links
            .into_iter()
            .map(|link| {
                let printed = printed_in(document.lines(link.page)?, &link.bounds);
                Ok(DocumentLink { printed, ..link })
            })
            .collect::<Result<_, CoreError>>()?,
        floats,
    })
}
