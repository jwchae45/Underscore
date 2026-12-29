//! Highlights and text boxes (page-local), sticky notes (document space) and captures
//! (project-scoped floating views).

use crate::error::CoreError;
use crate::facade::Core;
use crate::geometry::{merge_quads_by_line, Bounds, Point};
use crate::util::{new_id, now};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, Row, SqliteConnection};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ColorId {
    H1,
    H2,
    H3,
    H4,
    H5,
}

impl ColorId {
    pub const ALL: [ColorId; 5] = [
        ColorId::H1,
        ColorId::H2,
        ColorId::H3,
        ColorId::H4,
        ColorId::H5,
    ];

    pub fn as_str(&self) -> &'static str {
        match self {
            ColorId::H1 => "H1",
            ColorId::H2 => "H2",
            ColorId::H3 => "H3",
            ColorId::H4 => "H4",
            ColorId::H5 => "H5",
        }
    }

    fn parse(value: &str) -> Result<ColorId, CoreError> {
        ColorId::ALL
            .into_iter()
            .find(|c| c.as_str() == value)
            .ok_or_else(|| CoreError::Store(format!("unknown color id {value:?}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Nib {
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Pen {
    /// Stroke width in PDF points.
    pub weight: f64,
    pub nib: Nib,
}

/// The geometry of a highlight, page-local PDF points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HighlightShape {
    /// One quad per text line.
    Text {
        quads: Vec<Bounds>,
    },
    Area {
        rect: Bounds,
    },
    Freeform {
        path: Vec<Point>,
        pen: Pen,
    },
}

impl HighlightShape {
    fn kind(&self) -> &'static str {
        match self {
            HighlightShape::Text { .. } => "text",
            HighlightShape::Area { .. } => "area",
            HighlightShape::Freeform { .. } => "freeform",
        }
    }

    fn is_finite(&self) -> bool {
        match self {
            HighlightShape::Text { quads } => {
                !quads.is_empty() && quads.iter().all(Bounds::is_finite)
            }
            HighlightShape::Area { rect } => rect.is_finite(),
            HighlightShape::Freeform { path, pen } => {
                !path.is_empty()
                    && path.iter().all(Point::is_finite)
                    && pen.weight.is_finite()
                    && pen.weight > 0.0
            }
        }
    }

    fn anchor_json(&self) -> Result<String, CoreError> {
        let value = match self {
            HighlightShape::Text { quads } => serde_json::to_value(quads),
            HighlightShape::Area { rect } => serde_json::to_value(rect),
            HighlightShape::Freeform { path, pen } => serde_json::to_value(serde_json::json!({
                "path": path,
                "pen": pen,
            })),
        };
        Ok(value?.to_string())
    }

    fn from_anchor(kind: &str, anchor: &str) -> Option<HighlightShape> {
        let shape = match kind {
            "text" => HighlightShape::Text {
                quads: merge_quads_by_line(&serde_json::from_str::<Vec<Bounds>>(anchor).ok()?),
            },
            "area" => HighlightShape::Area {
                rect: serde_json::from_str(anchor).ok()?,
            },
            "freeform" => {
                #[derive(Deserialize)]
                struct Freeform {
                    path: Vec<Point>,
                    pen: Pen,
                }
                let f: Freeform = serde_json::from_str(anchor).ok()?;
                HighlightShape::Freeform {
                    path: f.path,
                    pen: f.pen,
                }
            }
            _ => return None,
        };
        shape.is_finite().then_some(shape)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Highlight {
    pub id: String,
    pub paper_key: String,
    pub page: i32,
    #[serde(flatten)]
    pub shape: HighlightShape,
    pub color_id: ColorId,
    /// Of highlighted text only.
    pub note_text: Option<String>,
    /// Of an area or a pen stroke only.
    pub name: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewHighlight {
    pub paper_key: String,
    pub page: i32,
    #[serde(flatten)]
    pub shape: HighlightShape,
    pub color_id: ColorId,
}

/// What the user made of a region of an image: `original` as it was read from the PDF, None for a
/// new one, and `rect` as it is now, None when it is no image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FigureEdit {
    pub id: String,
    pub paper_key: String,
    pub page: i32,
    pub original: Option<Bounds>,
    pub rect: Option<Bounds>,
    pub created_at: String,
}

/// A sticky note, anchored in document space: `x` across the page column, `y` cumulative
/// down the document, both in PDF points; `w` and `h` the card size in points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StickyNote {
    pub id: String,
    pub paper_key: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub title: String,
    pub color_id: ColorId,
    pub body: String,
    pub visible: bool,
    pub created_at: String,
    pub updated_at: String,
}

pub const NOTE_DEFAULT_W: f64 = 180.0;
pub const NOTE_DEFAULT_H: f64 = 120.0;
pub const NOTE_MIN_W: f64 = 90.0;
pub const NOTE_MIN_H: f64 = 60.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewStickyNote {
    pub paper_key: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub w: Option<f64>,
    #[serde(default)]
    pub h: Option<f64>,
    #[serde(default)]
    pub color_id: Option<ColorId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StickyNoteEdit {
    pub title: String,
    pub color_id: ColorId,
    pub body: String,
}

/// Text that the user wrote onto a page, without a card around it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextBox {
    pub id: String,
    pub paper_key: String,
    pub page: i32,
    /// Page-local points. The lines break at its width.
    pub rect: Bounds,
    pub text: String,
    /// The text is the LaTeX of one formula, whose lines do not break.
    #[serde(default)]
    pub is_formula: bool,
    pub size_pt: f64,
    /// `#rrggbb`. `None` is black.
    pub color: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewTextBox {
    pub paper_key: String,
    pub page: i32,
    pub rect: Bounds,
    pub text: String,
    #[serde(default)]
    pub is_formula: bool,
    pub size_pt: f64,
    pub color: Option<String>,
}

/// A capture: a page region (page-local points) shown in a floating window whose geometry
/// (`window`) is in the viewer's own layer pixels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Capture {
    pub id: String,
    pub project_id: String,
    pub paper_key: String,
    pub page: i32,
    pub region: Bounds,
    pub window: Bounds,
    pub name: String,
    pub visible: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewCapture {
    pub project_id: String,
    pub paper_key: String,
    pub page: i32,
    pub region: Bounds,
    pub window: Bounds,
}

/// Marks to store as they are, and the ids of marks to delete.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarkChanges {
    pub highlights: Vec<Highlight>,
    pub notes: Vec<StickyNote>,
    pub captures: Vec<Capture>,
    pub deleted_highlights: Vec<String>,
    pub deleted_notes: Vec<String>,
    pub deleted_captures: Vec<String>,
    pub figure_edits: Vec<FigureEdit>,
    pub deleted_figure_edits: Vec<String>,
    pub text_boxes: Vec<TextBox>,
    pub deleted_text_boxes: Vec<String>,
}

/// A read that may have skipped rows it could not interpret.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Listed<T> {
    pub items: Vec<T>,
    pub skipped: usize,
}

fn require_finite_bounds(b: &Bounds, what: &str) -> Result<(), CoreError> {
    if b.is_finite() && b.w > 0.0 && b.h > 0.0 {
        Ok(())
    } else {
        Err(CoreError::InvalidInput(format!(
            "{what} is not a finite box with positive size"
        )))
    }
}

fn require_page(paper_key: &str, page: i32) -> Result<(), CoreError> {
    crate::paper_key::require_valid(paper_key)?;
    if page < 1 {
        return Err(CoreError::InvalidInput(
            "the page of a mark must be 1 or more".to_owned(),
        ));
    }
    Ok(())
}

fn require_highlight(paper_key: &str, page: i32, shape: &HighlightShape) -> Result<(), CoreError> {
    require_page(paper_key, page)?;
    if !shape.is_finite() {
        return Err(CoreError::InvalidInput(
            "a highlight's geometry must be finite and non-empty".to_owned(),
        ));
    }
    Ok(())
}

fn require_figure_edit(edit: &FigureEdit) -> Result<(), CoreError> {
    require_page(&edit.paper_key, edit.page)?;
    let boxes = [&edit.original, &edit.rect];
    if boxes.iter().all(|b| b.is_none()) {
        return Err(CoreError::InvalidInput(
            "an edit of a region needs the region it was or the one it is".to_owned(),
        ));
    }
    let mut boxes = boxes.into_iter().flatten();
    boxes.try_for_each(|b| require_finite_bounds(b, "the region of an image"))
}

fn require_text_box(text_box: &TextBox) -> Result<(), CoreError> {
    require_page(&text_box.paper_key, text_box.page)?;
    require_finite_bounds(&text_box.rect, "a text box")?;
    if text_box.text.trim().is_empty() {
        return Err(CoreError::InvalidInput("a text box needs a text".to_owned()));
    }
    if let Some(color) = &text_box.color {
        if !crate::settings::is_palette_hex(color) {
            return Err(CoreError::InvalidInput(format!("{color:?} is not a #rrggbb color")));
        }
    }
    if !(text_box.size_pt.is_finite() && text_box.size_pt > 0.0) {
        return Err(CoreError::InvalidInput("the letters of a text box need a size".to_owned()));
    }
    Ok(())
}

fn require_note(paper_key: &str, x: f64, y: f64, w: f64, h: f64) -> Result<(), CoreError> {
    crate::paper_key::require_valid(paper_key)?;
    require_finite_bounds(&Bounds { x, y, w, h }, "a sticky note's position and size")
}

fn require_capture(
    paper_key: &str,
    page: i32,
    region: &Bounds,
    window: &Bounds,
) -> Result<(), CoreError> {
    require_page(paper_key, page)?;
    require_finite_bounds(region, "a capture region")?;
    require_finite_bounds(window, "a capture window")
}

async fn put_figure_edit(db: &mut SqliteConnection, edit: &FigureEdit) -> Result<(), CoreError> {
    let json = |b: &Option<Bounds>| b.as_ref().map(serde_json::to_string).transpose();
    sqlx::query(
        "INSERT OR REPLACE INTO figure_edits (id, paper_key, page, original, rect, created_at) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(&edit.id)
    .bind(&edit.paper_key)
    .bind(edit.page)
    .bind(json(&edit.original)?)
    .bind(json(&edit.rect)?)
    .bind(&edit.created_at)
    .execute(db)
    .await?;
    Ok(())
}

async fn put_text_box(db: &mut SqliteConnection, text_box: &TextBox) -> Result<(), CoreError> {
    sqlx::query(
        "INSERT OR REPLACE INTO text_boxes (id, paper_key, page, x, y, w, h, text, is_formula, size_pt, color, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&text_box.id)
    .bind(&text_box.paper_key)
    .bind(text_box.page)
    .bind(text_box.rect.x)
    .bind(text_box.rect.y)
    .bind(text_box.rect.w)
    .bind(text_box.rect.h)
    .bind(&text_box.text)
    .bind(text_box.is_formula)
    .bind(text_box.size_pt)
    .bind(&text_box.color)
    .bind(&text_box.created_at)
    .bind(&text_box.updated_at)
    .execute(db)
    .await?;
    Ok(())
}

async fn put_highlight(db: &mut SqliteConnection, mark: &Highlight) -> Result<(), CoreError> {
    sqlx::query(
        "INSERT OR REPLACE INTO highlights (id, paper_key, page, kind, anchor, color_id, note_text, name, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&mark.id)
    .bind(&mark.paper_key)
    .bind(mark.page as i64)
    .bind(mark.shape.kind())
    .bind(mark.shape.anchor_json()?)
    .bind(mark.color_id.as_str())
    .bind(&mark.note_text)
    .bind(&mark.name)
    .bind(&mark.created_at)
    .bind(&mark.updated_at)
    .execute(db)
    .await?;
    Ok(())
}

async fn put_note(db: &mut SqliteConnection, note: &StickyNote) -> Result<(), CoreError> {
    sqlx::query(AssertSqlSafe(format!(
        "INSERT OR REPLACE INTO sticky_notes ({NOTE_COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )))
    .bind(&note.id)
    .bind(&note.paper_key)
    .bind(note.x)
    .bind(note.y)
    .bind(note.w)
    .bind(note.h)
    .bind(&note.title)
    .bind(note.color_id.as_str())
    .bind(&note.body)
    .bind(note.visible as i64)
    .bind(&note.created_at)
    .bind(&note.updated_at)
    .execute(db)
    .await?;
    Ok(())
}

async fn put_capture(db: &mut SqliteConnection, capture: &Capture) -> Result<(), CoreError> {
    sqlx::query(AssertSqlSafe(format!(
        "INSERT OR REPLACE INTO captures ({CAPTURE_COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
    )))
    .bind(&capture.id)
    .bind(&capture.project_id)
    .bind(&capture.paper_key)
    .bind(capture.page as i64)
    .bind(capture.region.x)
    .bind(capture.region.y)
    .bind(capture.region.w)
    .bind(capture.region.h)
    .bind(capture.window.x)
    .bind(capture.window.y)
    .bind(capture.window.w)
    .bind(capture.window.h)
    .bind(&capture.name)
    .bind(capture.visible as i64)
    .bind(&capture.created_at)
    .bind(&capture.updated_at)
    .execute(db)
    .await?;
    Ok(())
}

fn next_numbered(names: impl Iterator<Item = String>, prefix: &str) -> String {
    let max = names
        .filter_map(|n| n.strip_prefix(prefix)?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("{prefix}{}", max + 1)
}

/// What the names of drawn highlights start with, none for highlighted text.
fn name_prefix(kind: &str) -> Option<&'static str> {
    match kind {
        "area" => Some("Area "),
        "freeform" => Some("Pen "),
        _ => None,
    }
}

/// Names the areas and pen strokes of a library that gave them notes: a note becomes the name, the
/// others are numbered in the order they were made.
pub(crate) async fn name_drawn_highlights(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
) -> Result<(), CoreError> {
    let rows: Vec<(String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT id, paper_key, kind, note_text FROM highlights WHERE kind != 'text' ORDER BY created_at, rowid",
    )
    .fetch_all(&mut **tx)
    .await?;
    let noted = |note: &Option<String>| {
        let note = note.as_deref().map(str::trim).filter(|n| !n.is_empty());
        note.map(str::to_owned)
    };
    let mut names: HashMap<(&str, &str), Vec<String>> = HashMap::new();
    for (_, paper, kind, note) in &rows {
        names.entry((paper, kind)).or_default().extend(noted(note));
    }
    for (id, paper, kind, note) in &rows {
        let Some(prefix) = name_prefix(kind) else {
            continue;
        };
        let taken = names.entry((paper, kind)).or_default();
        let name = noted(note).unwrap_or_else(|| {
            let name = next_numbered(taken.iter().cloned(), prefix);
            taken.push(name.clone());
            name
        });
        sqlx::query("UPDATE highlights SET name = ?, note_text = NULL WHERE id = ?")
            .bind(name)
            .bind(id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

fn note_from(row: &SqliteRow) -> Result<StickyNote, CoreError> {
    Ok(StickyNote {
        id: row.try_get("id")?,
        paper_key: row.try_get("paper_key")?,
        x: row.try_get("x")?,
        y: row.try_get("y")?,
        w: row.try_get("w")?,
        h: row.try_get("h")?,
        title: row.try_get("title")?,
        color_id: ColorId::parse(&row.try_get::<String, _>("color_id")?)?,
        body: row.try_get("body")?,
        visible: row.try_get::<i64, _>("visible")? == 1,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

fn capture_from(row: &SqliteRow) -> Result<Capture, CoreError> {
    Ok(Capture {
        id: row.try_get("id")?,
        project_id: row.try_get("project_id")?,
        paper_key: row.try_get("paper_key")?,
        page: row.try_get::<i64, _>("page")? as i32,
        region: Bounds {
            x: row.try_get("region_x")?,
            y: row.try_get("region_y")?,
            w: row.try_get("region_w")?,
            h: row.try_get("region_h")?,
        },
        window: Bounds {
            x: row.try_get("window_x")?,
            y: row.try_get("window_y")?,
            w: row.try_get("window_w")?,
            h: row.try_get("window_h")?,
        },
        name: row.try_get("name")?,
        visible: row.try_get::<i64, _>("visible")? == 1,
        created_at: row.try_get("created_at")?,
        updated_at: row.try_get("updated_at")?,
    })
}

const NOTE_COLUMNS: &str =
    "id, paper_key, x, y, w, h, title, color_id, body, visible, created_at, updated_at";
const CAPTURE_COLUMNS: &str = "id, project_id, paper_key, page, region_x, region_y, region_w, region_h, window_x, window_y, window_w, window_h, name, visible, created_at, updated_at";

pub struct Marks<'a> {
    core: &'a Core,
}

impl Core {
    pub fn marks(&self) -> Marks<'_> {
        Marks { core: self }
    }
}

impl Marks<'_> {
    /// Stores marks with the ids, names and times they come with, over what has the same id, and
    /// deletes others. Nothing changes when one of them is not valid.
    pub async fn put_marks(&self, mut changes: MarkChanges) -> Result<(), CoreError> {
        for mark in &changes.highlights {
            require_highlight(&mark.paper_key, mark.page, &mark.shape)?;
        }
        changes.figure_edits.iter().try_for_each(require_figure_edit)?;
        changes.text_boxes.iter().try_for_each(require_text_box)?;
        for note in &changes.notes {
            require_note(&note.paper_key, note.x, note.y, note.w, note.h)?;
        }
        for capture in &changes.captures {
            require_capture(&capture.paper_key, capture.page, &capture.region, &capture.window)?;
        }
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let papers = (changes.highlights.iter_mut().map(|mark| &mut mark.paper_key))
            .chain(changes.figure_edits.iter_mut().map(|edit| &mut edit.paper_key))
            .chain(changes.text_boxes.iter_mut().map(|text_box| &mut text_box.paper_key))
            .chain(changes.notes.iter_mut().map(|note| &mut note.paper_key))
            .chain(changes.captures.iter_mut().map(|capture| &mut capture.paper_key));
        for paper_key in papers {
            *paper_key = keys.now(paper_key).to_owned();
        }
        let mut tx = library.store.begin().await?;
        for (delete, ids) in [
            ("DELETE FROM highlights WHERE id = ?", &changes.deleted_highlights),
            ("DELETE FROM figure_edits WHERE id = ?", &changes.deleted_figure_edits),
            ("DELETE FROM text_boxes WHERE id = ?", &changes.deleted_text_boxes),
            ("DELETE FROM sticky_notes WHERE id = ?", &changes.deleted_notes),
            ("DELETE FROM captures WHERE id = ?", &changes.deleted_captures),
        ] {
            for id in ids {
                sqlx::query(delete).bind(id).execute(&mut *tx).await?;
            }
        }
        for mark in &changes.highlights {
            put_highlight(&mut tx, mark).await?;
        }
        for edit in &changes.figure_edits {
            put_figure_edit(&mut tx, edit).await?;
        }
        for text_box in &changes.text_boxes {
            put_text_box(&mut tx, text_box).await?;
        }
        for note in &changes.notes {
            put_note(&mut tx, note).await?;
        }
        for capture in &changes.captures {
            put_capture(&mut tx, capture).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub async fn highlights(&self, paper_key: &str) -> Result<Listed<Highlight>, CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        let rows = sqlx::query(
            "SELECT id, paper_key, page, kind, anchor, color_id, note_text, name, created_at, updated_at FROM highlights WHERE paper_key = ? ORDER BY created_at, rowid",
        )
        .bind(paper_key)
        .fetch_all(library.store.pool())
        .await?;
        let mut items = Vec::with_capacity(rows.len());
        let mut skipped = 0;
        for row in &rows {
            let kind: String = row.try_get("kind")?;
            let anchor: String = row.try_get("anchor")?;
            let Some(shape) = HighlightShape::from_anchor(&kind, &anchor) else {
                skipped += 1;
                continue;
            };
            items.push(Highlight {
                id: row.try_get("id")?,
                paper_key: row.try_get("paper_key")?,
                page: row.try_get::<i64, _>("page")? as i32,
                shape,
                color_id: ColorId::parse(&row.try_get::<String, _>("color_id")?)?,
                note_text: row.try_get("note_text")?,
                name: row.try_get("name")?,
                created_at: row.try_get("created_at")?,
                updated_at: row.try_get("updated_at")?,
            });
        }
        Ok(Listed { items, skipped })
    }

    /// Creates a highlight. An area is named `Area N` within the paper, a pen stroke `Pen N`.
    pub async fn create_highlight(&self, input: NewHighlight) -> Result<Highlight, CoreError> {
        require_highlight(&input.paper_key, input.page, &input.shape)?;
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(&input.paper_key);
        let name = match name_prefix(input.shape.kind()) {
            Some(prefix) => {
                let taken: Vec<String> = sqlx::query_scalar(
                    "SELECT name FROM highlights WHERE paper_key = ? AND kind = ? AND name IS NOT NULL",
                )
                .bind(paper_key)
                .bind(input.shape.kind())
                .fetch_all(library.store.pool())
                .await?;
                Some(next_numbered(taken.into_iter(), prefix))
            }
            None => None,
        };
        let stamp = now();
        let highlight = Highlight {
            id: new_id(),
            paper_key: paper_key.to_owned(),
            page: input.page,
            shape: input.shape,
            color_id: input.color_id,
            note_text: None,
            name,
            created_at: stamp.clone(),
            updated_at: stamp,
        };
        put_highlight(&mut *library.store.pool().acquire().await?, &highlight).await?;
        Ok(highlight)
    }

    pub async fn set_highlight_color(&self, id: &str, color_id: ColorId) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("UPDATE highlights SET color_id = ?, updated_at = ? WHERE id = ?")
            .bind(color_id.as_str())
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    /// Fails with `InvalidInput` when the highlight is an area or a pen stroke.
    pub async fn set_highlight_note(
        &self,
        id: &str,
        note_text: Option<&str>,
    ) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let written = sqlx::query(
            "UPDATE highlights SET note_text = ?, updated_at = ? WHERE id = ? AND kind = 'text'",
        )
        .bind(note_text)
        .bind(now())
        .bind(id)
        .execute(library.store.pool())
        .await?;
        match written.rows_affected() {
            0 => Err(CoreError::InvalidInput(
                "Only highlighted text can have a note.".to_owned(),
            )),
            _ => Ok(()),
        }
    }

    /// Fails with `InvalidInput` when the name is blank or the highlight is one of text.
    pub async fn rename_highlight(&self, id: &str, name: &str) -> Result<(), CoreError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::InvalidInput(
                "The name of a highlight cannot be blank.".to_owned(),
            ));
        }
        let library = self.core.library()?;
        let written = sqlx::query(
            "UPDATE highlights SET name = ?, updated_at = ? WHERE id = ? AND kind != 'text'",
        )
        .bind(name)
        .bind(now())
        .bind(id)
        .execute(library.store.pool())
        .await?;
        match written.rows_affected() {
            0 => Err(CoreError::InvalidInput(
                "Only an area or a pen stroke can have a name.".to_owned(),
            )),
            _ => Ok(()),
        }
    }

    pub async fn delete_highlight(&self, id: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("DELETE FROM highlights WHERE id = ?")
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    /// In the order they were made.
    pub async fn figure_edits(&self, paper_key: &str) -> Result<Vec<FigureEdit>, CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        let rows = sqlx::query(
            "SELECT id, paper_key, page, original, rect, created_at FROM figure_edits WHERE paper_key = ? ORDER BY created_at, rowid",
        )
        .bind(paper_key)
        .fetch_all(library.store.pool())
        .await?;
        let bounds = |row: &SqliteRow, column| {
            let json: Option<String> = row.try_get(column)?;
            Ok::<_, CoreError>(json.map(|json| serde_json::from_str(&json)).transpose()?)
        };
        let edit = |row: &SqliteRow| {
            Ok(FigureEdit {
                id: row.try_get("id")?,
                paper_key: row.try_get("paper_key")?,
                page: row.try_get("page")?,
                original: bounds(row, "original")?,
                rect: bounds(row, "rect")?,
                created_at: row.try_get("created_at")?,
            })
        };
        rows.iter().map(edit).collect()
    }

    pub async fn create_text_box(&self, input: NewTextBox) -> Result<TextBox, CoreError> {
        self.write_text_box(new_id(), now(), input).await
    }

    /// Fails with `InvalidInput` when there is no text box of this id on the paper.
    pub async fn edit_text_box(&self, id: &str, input: NewTextBox) -> Result<TextBox, CoreError> {
        let all = self.text_boxes(&input.paper_key).await?;
        let old = all.into_iter().find(|text_box| text_box.id == id);
        let old = old.ok_or_else(|| CoreError::InvalidInput(format!("there is no text box {id}")))?;
        self.write_text_box(old.id, old.created_at, input).await
    }

    async fn write_text_box(
        &self,
        id: String,
        created_at: String,
        input: NewTextBox,
    ) -> Result<TextBox, CoreError> {
        let NewTextBox { paper_key, page, rect, text, is_formula, size_pt, color } = input;
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let text_box = TextBox {
            id,
            paper_key: keys.now(&paper_key).to_owned(),
            page,
            rect,
            text,
            is_formula,
            size_pt,
            color,
            created_at,
            updated_at: now(),
        };
        require_text_box(&text_box)?;
        put_text_box(&mut *library.store.pool().acquire().await?, &text_box).await?;
        Ok(text_box)
    }

    pub async fn delete_text_box(&self, id: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("DELETE FROM text_boxes WHERE id = ?")
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    /// In the order they were made.
    pub async fn text_boxes(&self, paper_key: &str) -> Result<Vec<TextBox>, CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let rows = sqlx::query("SELECT * FROM text_boxes WHERE paper_key = ? ORDER BY created_at, rowid")
            .bind(keys.now(paper_key))
            .fetch_all(library.store.pool())
            .await?;
        let text_box = |row: &SqliteRow| {
            Ok(TextBox {
                id: row.try_get("id")?,
                paper_key: row.try_get("paper_key")?,
                page: row.try_get("page")?,
                rect: Bounds {
                    x: row.try_get("x")?,
                    y: row.try_get("y")?,
                    w: row.try_get("w")?,
                    h: row.try_get("h")?,
                },
                text: row.try_get("text")?,
                is_formula: row.try_get("is_formula")?,
                size_pt: row.try_get("size_pt")?,
                color: row.try_get("color")?,
                created_at: row.try_get("created_at")?,
                updated_at: row.try_get("updated_at")?,
            })
        };
        rows.iter().map(text_box).collect()
    }

    pub async fn notes(&self, paper_key: &str) -> Result<Vec<StickyNote>, CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        let rows = sqlx::query(AssertSqlSafe(format!(
            "SELECT {NOTE_COLUMNS} FROM sticky_notes WHERE paper_key = ? ORDER BY created_at, rowid"
        )))
        .bind(paper_key)
        .fetch_all(library.store.pool())
        .await?;
        rows.iter().map(note_from).collect()
    }

    /// Creates an empty note at a document-space position, auto-named `Note N`.
    pub async fn create_note(&self, input: NewStickyNote) -> Result<StickyNote, CoreError> {
        self.write_note(input, None, String::new()).await
    }

    /// Creates a note that has its text from the start. Without a title it is named `Note N`.
    pub async fn write_note(
        &self,
        input: NewStickyNote,
        title: Option<String>,
        body: String,
    ) -> Result<StickyNote, CoreError> {
        let w = input.w.unwrap_or(NOTE_DEFAULT_W).max(NOTE_MIN_W);
        let h = input.h.unwrap_or(NOTE_DEFAULT_H).max(NOTE_MIN_H);
        require_note(&input.paper_key, input.x, input.y, w, h)?;
        let library = self.core.library()?;
        let existing = self.notes(&input.paper_key).await?;
        let keys = library.keys.read().await;
        let stamp = now();
        let note = StickyNote {
            id: new_id(),
            paper_key: keys.now(&input.paper_key).to_owned(),
            x: input.x,
            y: input.y,
            w,
            h,
            title: title.unwrap_or_else(|| {
                next_numbered(existing.into_iter().map(|n| n.title), "Note ")
            }),
            color_id: input.color_id.unwrap_or(ColorId::H1),
            body,
            visible: true,
            created_at: stamp.clone(),
            updated_at: stamp,
        };
        put_note(&mut *library.store.pool().acquire().await?, &note).await?;
        Ok(note)
    }

    pub async fn edit_note(&self, id: &str, edit: StickyNoteEdit) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("UPDATE sticky_notes SET title = ?, color_id = ?, body = ?, updated_at = ? WHERE id = ?")
            .bind(edit.title)
            .bind(edit.color_id.as_str())
            .bind(edit.body)
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn move_note(&self, id: &str, position: Point) -> Result<(), CoreError> {
        if !position.is_finite() {
            return Err(CoreError::InvalidInput(
                "a sticky note position must be finite".to_owned(),
            ));
        }
        let library = self.core.library()?;
        sqlx::query("UPDATE sticky_notes SET x = ?, y = ?, updated_at = ? WHERE id = ?")
            .bind(position.x)
            .bind(position.y)
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn resize_note(&self, id: &str, w: f64, h: f64) -> Result<(), CoreError> {
        if !(w.is_finite() && h.is_finite() && w >= NOTE_MIN_W && h >= NOTE_MIN_H) {
            return Err(CoreError::InvalidInput(format!(
                "a sticky note must be at least {NOTE_MIN_W} x {NOTE_MIN_H} points"
            )));
        }
        let library = self.core.library()?;
        sqlx::query("UPDATE sticky_notes SET w = ?, h = ?, updated_at = ? WHERE id = ?")
            .bind(w)
            .bind(h)
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn set_note_visible(&self, id: &str, visible: bool) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("UPDATE sticky_notes SET visible = ?, updated_at = ? WHERE id = ?")
            .bind(visible as i64)
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn set_all_notes_visible(
        &self,
        paper_key: &str,
        visible: bool,
    ) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        sqlx::query("UPDATE sticky_notes SET visible = ?, updated_at = ? WHERE paper_key = ?")
            .bind(visible as i64)
            .bind(now())
            .bind(paper_key)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn delete_note(&self, id: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("DELETE FROM sticky_notes WHERE id = ?")
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn captures(
        &self,
        project_id: &str,
        paper_key: &str,
    ) -> Result<Vec<Capture>, CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        let rows = sqlx::query(AssertSqlSafe(format!(
            "SELECT {CAPTURE_COLUMNS} FROM captures WHERE project_id = ? AND paper_key = ? ORDER BY created_at, rowid"
        )))
        .bind(project_id)
        .bind(paper_key)
        .fetch_all(library.store.pool())
        .await?;
        rows.iter().map(capture_from).collect()
    }

    /// Creates a capture, auto-named `Capture N` within the project and paper.
    pub async fn create_capture(&self, input: NewCapture) -> Result<Capture, CoreError> {
        require_capture(&input.paper_key, input.page, &input.region, &input.window)?;
        let library = self.core.library()?;
        let existing = self.captures(&input.project_id, &input.paper_key).await?;
        let keys = library.keys.read().await;
        let stamp = now();
        let capture = Capture {
            id: new_id(),
            project_id: input.project_id,
            paper_key: keys.now(&input.paper_key).to_owned(),
            page: input.page,
            region: input.region,
            window: input.window,
            name: next_numbered(existing.into_iter().map(|c| c.name), "Capture "),
            visible: true,
            created_at: stamp.clone(),
            updated_at: stamp,
        };
        put_capture(&mut *library.store.pool().acquire().await?, &capture).await?;
        Ok(capture)
    }

    pub async fn set_capture_window(&self, id: &str, window: Bounds) -> Result<(), CoreError> {
        require_finite_bounds(&window, "a capture window")?;
        let library = self.core.library()?;
        sqlx::query(
            "UPDATE captures SET window_x = ?, window_y = ?, window_w = ?, window_h = ?, updated_at = ? WHERE id = ?",
        )
        .bind(window.x)
        .bind(window.y)
        .bind(window.w)
        .bind(window.h)
        .bind(now())
        .bind(id)
        .execute(library.store.pool())
        .await?;
        Ok(())
    }

    /// Cuts a capture anew from its page, which gives its window another shape.
    pub async fn set_capture_region(
        &self,
        id: &str,
        region: Bounds,
        window: Bounds,
    ) -> Result<(), CoreError> {
        require_finite_bounds(&region, "a capture region")?;
        require_finite_bounds(&window, "a capture window")?;
        let library = self.core.library()?;
        sqlx::query(
            "UPDATE captures SET region_x = ?, region_y = ?, region_w = ?, region_h = ?, \
             window_x = ?, window_y = ?, window_w = ?, window_h = ?, updated_at = ? WHERE id = ?",
        )
        .bind(region.x)
        .bind(region.y)
        .bind(region.w)
        .bind(region.h)
        .bind(window.x)
        .bind(window.y)
        .bind(window.w)
        .bind(window.h)
        .bind(now())
        .bind(id)
        .execute(library.store.pool())
        .await?;
        Ok(())
    }

    pub async fn rename_capture(&self, id: &str, name: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("UPDATE captures SET name = ?, updated_at = ? WHERE id = ?")
            .bind(name.trim())
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn set_capture_visible(&self, id: &str, visible: bool) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("UPDATE captures SET visible = ?, updated_at = ? WHERE id = ?")
            .bind(visible as i64)
            .bind(now())
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn set_all_captures_visible(
        &self,
        project_id: &str,
        paper_key: &str,
        visible: bool,
    ) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        sqlx::query("UPDATE captures SET visible = ?, updated_at = ? WHERE project_id = ? AND paper_key = ?")
            .bind(visible as i64)
            .bind(now())
            .bind(project_id)
            .bind(paper_key)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }

    pub async fn delete_capture(&self, id: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query("DELETE FROM captures WHERE id = ?")
            .bind(id)
            .execute(library.store.pool())
            .await?;
        Ok(())
    }
}
