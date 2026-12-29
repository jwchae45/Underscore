//! The tools that change the library.

use crate::library::{active_project, explain, held, open, open_online};
use crate::server::{captures, metrics, Server};
use underscore_core::details::ProjectDetails;
use underscore_core::export::ExportMode;
use underscore_core::geometry::{Bounds, Point};
use underscore_core::marks::{
    ColorId, HighlightShape, NewCapture, NewHighlight, NewTextBox, StickyNote, StickyNoteEdit,
};
use underscore_core::oa::{FetchOutcome, NoOaReason};
use underscore_core::projects::{Project, ProjectStatus, ProjectTab};
use underscore_core::references::{Author, NewReference, ProjectReference, ReferenceEdit};
use underscore_core::Core;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::{schemars, tool, tool_router};
use serde::Deserialize;
use std::path::PathBuf;

/// One of the five colors, as get_marks gives them.
#[derive(Deserialize, schemars::JsonSchema, Clone, Copy)]
pub enum Color {
    H1,
    H2,
    H3,
    H4,
    H5,
}

impl From<Color> for ColorId {
    fn from(color: Color) -> ColorId {
        match color {
            Color::H1 => ColorId::H1,
            Color::H2 => ColorId::H2,
            Color::H3 => ColorId::H3,
            Color::H4 => ColorId::H4,
            Color::H5 => ColorId::H5,
        }
    }
}

/// A part of a page in points from its top left corner. A picture of view_page says how many
/// pixels a point has.
#[derive(Deserialize, schemars::JsonSchema, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub struct Region {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NoteChange {
    /// Key of the paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The id of the note, as get_marks gives it.
    note: String,
    /// The new title.
    title: Option<String>,
    /// The new text in Markdown, in place of the whole old one.
    text: Option<String>,
    color: Option<Color>,
    is_hidden: Option<bool>,
    /// Moves the note to this page, from 1. Needs `place`.
    page: Option<i32>,
    /// The new place and size on `page`.
    place: Option<Region>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextBoxPut {
    /// Key of the paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The id of the text box to change, as get_marks gives it. Leave out for a new one.
    text_box: Option<String>,
    /// The page, from 1. A new text box needs it.
    page: Option<i32>,
    /// Where it lies. The lines break at its width. A new text box needs it.
    region: Option<Region>,
    /// Plain text, or LaTeX for a formula. A new text box needs it.
    text: Option<String>,
    /// Whether `text` is the LaTeX of one formula, without dollar signs, to be drawn as such. Default for a new one: false.
    is_formula: Option<bool>,
    /// The size of the letters in points. A new text box needs it.
    size: Option<f64>,
    /// Any color as #rrggbb. Default for a new one: black.
    color: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HighlightNew {
    /// Key of the paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The page, from 1.
    page: i32,
    /// The words to highlight, as they are printed on the page. Leave out when `region` is given.
    text: Option<String>,
    /// Which of the places to take when the page has the words more than once, from 1.
    occurrence: Option<usize>,
    /// The part of the page to highlight. Leave out when `text` is given.
    region: Option<Region>,
    /// Default: H1.
    color: Option<Color>,
    /// The user's memo for a text, or the name of a region.
    memo: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HighlightChange {
    /// Key of the paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The id of the highlight, as get_marks gives it.
    highlight: String,
    color: Option<Color>,
    /// The new memo of a highlighted text, empty for none, or the new name of a region or a pen
    /// stroke.
    memo: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureNew {
    /// Key of the paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The id of the project the capture belongs to. Default: the one used last that has the paper in
    /// a tab.
    project: Option<String>,
    /// The page, from 1.
    page: i32,
    region: Region,
    /// Default: "Capture" and the next number.
    name: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CaptureChange {
    /// Key of the paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The id of the capture, as get_marks gives it.
    capture: String,
    name: Option<String>,
    is_hidden: Option<bool>,
    /// Another part of the same page to show.
    region: Option<Region>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MarkOnly {
    /// Key of the paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The id of a highlight, a note or a capture, as get_marks gives it.
    mark: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferenceNew {
    /// Key of the citing paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The id of the project. Default: the one used last that has the paper in a tab.
    project: Option<String>,
    title: String,
    #[serde(default)]
    authors: Vec<String>,
    year: Option<i32>,
    doi: Option<String>,
    /// The pages that cite the work, such as "3, 5, 9-10".
    cited_on_pages: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferenceChange {
    /// Key of the citing paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The id of the project. Default: the one used last that has the paper in a tab.
    project: Option<String>,
    /// The id of the reference, as get_references gives it.
    reference: String,
    title: Option<String>,
    /// All authors, in place of the old ones.
    authors: Option<Vec<String>>,
    year: Option<i32>,
    /// Empty for none.
    doi: Option<String>,
    /// The pages that cite the work, such as "3, 5, 9-10".
    cited_on_pages: Option<String>,
    is_hidden: Option<bool>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReferenceOnly {
    /// Key of the citing paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The id of the project. Default: the one used last that has the paper in a tab.
    project: Option<String>,
    /// The id of the reference, as get_references gives it.
    reference: String,
}

#[derive(Deserialize, schemars::JsonSchema, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Planned,
    Reading,
    Done,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectChange {
    /// The id of the project, as get_library gives it. Default: the project used last.
    project: Option<String>,
    /// The name of the project, which is also the title of its main paper.
    name: Option<String>,
    status: Option<Status>,
    /// The names of all tags the project is to have, in place of the old ones. A tag that does not
    /// exist is made.
    tags: Option<Vec<String>>,
    /// All authors of the main paper, in place of the old ones.
    authors: Option<Vec<String>>,
    /// The year of the main paper.
    year: Option<i32>,
    /// Where the main paper was published. Empty for none.
    venue: Option<String>,
    /// The DOI of the main paper. Empty for none.
    doi: Option<String>,
    /// The arXiv id of the main paper. Empty for none.
    arxiv_id: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectOnly {
    /// The id of the project, as get_library gives it.
    project: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagChange {
    /// The name of the tag.
    tag: String,
    new_name: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagOnly {
    /// The name of the tag.
    tag: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TabOnly {
    /// The id of the project. Default: the project used last, to close a tab the one of them that
    /// has the paper in a tab.
    project: Option<String>,
    /// Key of the paper.
    paper: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TabName {
    /// The id of the project. Default: the one used last that has the paper in a tab.
    project: Option<String>,
    /// Key of the paper the tab shows.
    paper: String,
    /// The new name. Empty for the title of the paper.
    name: String,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ExportTo {
    /// Key of the paper. Default: the paper of the active tab.
    paper: Option<String>,
    /// The whole path of the new PDF. A file that is there is not replaced.
    path: PathBuf,
    /// Puts the marks into a layer that a PDF viewer can hide. Default: false.
    #[serde(default)]
    in_layer: bool,
}

#[derive(Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FetchOnly {
    /// Key of the paper, as get_references gives it.
    paper: String,
}

async fn project_of(core: &Core, project: Option<String>) -> Result<Project, String> {
    match project {
        Some(id) => core
            .projects()
            .get(&id)
            .await
            .map_err(explain)?
            .ok_or_else(|| format!("There is no project {id}. get_library lists them.")),
        None => active_project(core)
            .await?
            .ok_or_else(|| "The library has no project.".to_owned()),
    }
}

/// The project a paper is a tab of: the given one, or else the one used last of all that have it.
async fn project_with(core: &Core, project: Option<String>, key: &str) -> Result<Project, String> {
    if let Some(id) = project {
        let project = project_of(core, Some(id)).await?;
        tab_of(core, &project, key).await?;
        return Ok(project);
    }
    for project in core.projects().list().await.map_err(explain)? {
        if tab_of(core, &project, key).await.is_ok() {
            return Ok(project);
        }
    }
    Err(format!(
        "{key} is a tab of no project. open_tab makes it one."
    ))
}

async fn note_of(core: &Core, key: &str, id: &str) -> Result<StickyNote, String> {
    let notes = core.marks().notes(key).await.map_err(explain)?;
    notes
        .into_iter()
        .find(|note| note.id == id)
        .ok_or_else(|| format!("{key} has no note {id}. get_marks lists its notes."))
}

async fn reference_of(
    core: &Core,
    project: &Project,
    key: &str,
    id: &str,
) -> Result<ProjectReference, String> {
    let listed = core.references().list(&project.id, key).await;
    listed
        .map_err(explain)?
        .into_iter()
        .find(|reference| reference.id == id)
        .ok_or_else(|| {
            format!(
                "The list of {key} in the project \"{}\" has no reference {id}. get_references \
                 gives the ids.",
                project.name
            )
        })
}

async fn tab_of(core: &Core, project: &Project, paper: &str) -> Result<ProjectTab, String> {
    let tabs = core.projects().tabs(&project.id).await.map_err(explain)?;
    tabs.into_iter()
        .find(|tab| tab.paper_key == paper)
        .ok_or_else(|| {
            format!(
                "The project \"{}\" has no tab with {paper}. get_library lists the tabs.",
                project.name
            )
        })
}

async fn tag_of(core: &Core, name: &str) -> Result<String, String> {
    let known = core.tags().list().await.map_err(explain)?;
    known
        .into_iter()
        .find(|tag| tag.name == name)
        .map(|tag| tag.id)
        .ok_or_else(|| format!("There is no tag \"{name}\". get_library shows them."))
}

/// The region, when it lies on the page.
async fn on_page(core: &Core, key: &str, page: i32, region: Region) -> Result<Bounds, String> {
    let metrics = metrics(core, key).await?;
    let page_box = metrics.page_box(page).ok_or_else(|| {
        format!(
            "There is no page {page}, this paper has pages 1 to {}.",
            metrics.pages.len()
        )
    })?;
    let Region { x, y, w, h } = region;
    let is_inside = x >= 0.0 && y >= 0.0 && x + w <= page_box.w && y + h <= page_box.h;
    if !(is_inside && w > 0.0 && h > 0.0) {
        return Err(format!(
            "The region does not lie on page {page}, which is {} points wide and {} high.",
            page_box.w, page_box.h
        ));
    }
    Ok(Bounds { x, y, w, h })
}

fn authors_from(names: Vec<String>) -> Vec<Author> {
    let last = names.len().saturating_sub(1);
    names
        .into_iter()
        .enumerate()
        .map(|(index, name)| Author {
            position: match index {
                0 => "first",
                index if index == last => "last",
                _ => "middle",
            }
            .to_owned(),
            name,
        })
        .collect()
}

fn unless_empty(value: String) -> Option<String> {
    Some(value).filter(|value| !value.trim().is_empty())
}

#[tool_router(router = changes, vis = "pub")]
impl Server {
    #[tool(
        description = "Change a sticky note: its title, text, color, place, size, or whether it is hidden. What is left out stays as it is. The old text cannot be brought back.",
        annotations(
            title = "Change a sticky note",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn change_note(
        &self,
        Parameters(change): Parameters<NoteChange>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, change.paper).await?;
        let note = note_of(&core, &key, &change.note).await?;
        let place = match (change.page, change.place) {
            (Some(page), Some(place)) => {
                let on_page = on_page(&core, &key, page, place).await?;
                let metrics = metrics(&core, &key).await?;
                metrics
                    .page_box(page)
                    .map(|page| (page.x + on_page.x, page.y + on_page.y, on_page))
            }
            (None, None) => None,
            _ => return Err("A new place needs both `page` and `place`.".to_owned()),
        };
        let marks = core.marks();
        if change.title.is_some() || change.text.is_some() || change.color.is_some() {
            let edit = StickyNoteEdit {
                title: change.title.unwrap_or(note.title),
                color_id: change.color.map_or(note.color_id, ColorId::from),
                body: change.text.unwrap_or(note.body),
            };
            marks.edit_note(&note.id, edit).await.map_err(explain)?;
        }
        if let Some((x, y, size)) = place {
            marks
                .move_note(&note.id, Point { x, y })
                .await
                .map_err(explain)?;
            marks
                .resize_note(&note.id, size.w, size.h)
                .await
                .map_err(explain)?;
        }
        if let Some(is_hidden) = change.is_hidden {
            marks
                .set_note_visible(&note.id, !is_hidden)
                .await
                .map_err(explain)?;
        }
        Ok(format!("Changed the note {} of {key}.", note.id))
    }

    #[tool(
        description = "Write text onto a page of a paper, or change a text box that is there. What is left out of a change stays as it is.",
        annotations(
            title = "Write or change a text box",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn put_text_box(
        &self,
        Parameters(put): Parameters<TextBoxPut>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, put.paper).await?;
        let marks = core.marks();
        let old = match &put.text_box {
            Some(id) => {
                let all = marks.text_boxes(&key).await.map_err(explain)?;
                let old = all.into_iter().find(|text_box| text_box.id == *id);
                Some(old.ok_or_else(|| {
                    format!("{key} has no text box {id}. get_marks lists its text boxes.")
                })?)
            }
            None => None,
        };
        let old = old.as_ref();
        let needs = |what| format!("A new text box needs `{what}`.");
        let page = put.page.or(old.map(|old| old.page));
        let page = page.ok_or_else(|| needs("page"))?;
        let rect = match (put.region, old) {
            (Some(region), _) => on_page(&core, &key, page, region).await?,
            (None, Some(old)) if old.page == page => old.rect,
            (None, Some(_)) => return Err("Another page needs a `region` on it.".to_owned()),
            (None, None) => return Err(needs("region")),
        };
        let text = put.text.or(old.map(|old| old.text.clone()));
        let size_pt = put.size.or(old.map(|old| old.size_pt));
        let input = NewTextBox {
            paper_key: key.clone(),
            page,
            rect,
            text: text.ok_or_else(|| needs("text"))?,
            is_formula: put.is_formula.unwrap_or(old.is_some_and(|old| old.is_formula)),
            size_pt: size_pt.ok_or_else(|| needs("size"))?,
            color: put.color.or(old.and_then(|old| old.color.clone())),
        };
        let written = match old {
            Some(old) => marks.edit_text_box(&old.id, input).await,
            None => marks.create_text_box(input).await,
        };
        let id = written.map_err(explain)?.id;
        Ok(format!("Wrote the text box {id} on page {page} of {key}."))
    }

    #[tool(
        description = "Highlight words on a page, or a region of it. The words have to stand on the page as given; line breaks and capitals do not matter.",
        annotations(
            title = "Add a highlight",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_highlight(
        &self,
        Parameters(new): Parameters<HighlightNew>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, new.paper).await?;
        let shape = match (new.text, new.region) {
            (Some(text), None) => {
                let mut places = core
                    .find()
                    .quads_on_page(&key, &text, new.page)
                    .await
                    .map_err(explain)?;
                let quads = match (places.len(), new.occurrence) {
                    (0, _) => {
                        return Err(format!(
                            "These words do not stand on page {} as given. Read the page with \
                             read_pages.",
                            new.page
                        ))
                    }
                    (1, None) => places.remove(0),
                    (count, None) => return Err(format!(
                        "Page {} has these words {count} times. Say which with `occurrence`, or \
                             give more words.",
                        new.page
                    )),
                    (count, Some(nth)) if (1..=count).contains(&nth) => places.remove(nth - 1),
                    (count, Some(_)) => {
                        return Err(format!(
                            "Page {} has these words {count} times, `occurrence` counts from 1.",
                            new.page
                        ))
                    }
                };
                HighlightShape::Text { quads }
            }
            (None, Some(region)) => HighlightShape::Area {
                rect: on_page(&core, &key, new.page, region).await?,
            },
            _ => return Err("Give either a text or a region.".to_owned()),
        };
        let is_text = matches!(shape, HighlightShape::Text { .. });
        let marks = core.marks();
        let highlight = marks
            .create_highlight(NewHighlight {
                paper_key: key.clone(),
                page: new.page,
                shape,
                color_id: new.color.map_or(ColorId::H1, ColorId::from),
            })
            .await
            .map_err(explain)?;
        if let Some(memo) = new.memo.and_then(unless_empty) {
            if is_text {
                marks.set_highlight_note(&highlight.id, Some(&memo)).await
            } else {
                marks.rename_highlight(&highlight.id, &memo).await
            }
            .map_err(explain)?;
        }
        Ok(format!(
            "Added the highlight {} to page {} of {key}.",
            highlight.id, new.page
        ))
    }

    #[tool(
        description = "Change the color of a highlight, or its memo or name.",
        annotations(
            title = "Change a highlight",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn change_highlight(
        &self,
        Parameters(change): Parameters<HighlightChange>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, change.paper).await?;
        let marks = core.marks();
        let listed = marks.highlights(&key).await.map_err(explain)?.items;
        let highlight = listed
            .into_iter()
            .find(|highlight| highlight.id == change.highlight)
            .ok_or_else(|| {
                format!(
                    "{key} has no highlight {}. get_marks lists them.",
                    change.highlight
                )
            })?;
        if let Some(memo) = change.memo {
            if matches!(highlight.shape, HighlightShape::Text { .. }) {
                let memo = unless_empty(memo);
                marks
                    .set_highlight_note(&highlight.id, memo.as_deref())
                    .await
            } else {
                marks.rename_highlight(&highlight.id, &memo).await
            }
            .map_err(explain)?;
        }
        if let Some(color) = change.color {
            marks
                .set_highlight_color(&highlight.id, color.into())
                .await
                .map_err(explain)?;
        }
        Ok(format!("Changed the highlight {} of {key}.", highlight.id))
    }

    #[tool(
        description = "Cut out a region of a page, such as a figure, a table or a formula, as a capture that floats over the paper in Underscore.",
        annotations(
            title = "Add a capture",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_capture(&self, Parameters(new): Parameters<CaptureNew>) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, new.paper).await?;
        let project = project_with(&core, new.project, &key).await?;
        let region = on_page(&core, &key, new.page, new.region).await?;
        let marks = core.marks();
        let capture = marks
            .create_capture(NewCapture {
                project_id: project.id,
                paper_key: key.clone(),
                page: new.page,
                region,
                window: Bounds {
                    x: 0.0,
                    y: 0.0,
                    ..region
                },
            })
            .await
            .map_err(explain)?;
        let name = new.name.and_then(unless_empty);
        if let Some(name) = &name {
            marks
                .rename_capture(&capture.id, name)
                .await
                .map_err(explain)?;
        }
        Ok(format!(
            "Added the capture \"{}\" ({}) of page {} of {key} to the project \"{}\".",
            name.as_deref().unwrap_or(&capture.name),
            capture.id,
            new.page,
            project.name
        ))
    }

    #[tool(
        description = "Change a capture: its name, whether it is hidden, or the part of its page that it shows.",
        annotations(
            title = "Change a capture",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn change_capture(
        &self,
        Parameters(change): Parameters<CaptureChange>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, change.paper).await?;
        let capture = captures(&core, &key)
            .await?
            .into_iter()
            .find(|capture| capture.id == change.capture)
            .ok_or_else(|| {
                format!(
                    "{key} has no capture {}. get_marks lists its captures.",
                    change.capture
                )
            })?;
        let marks = core.marks();
        if let Some(region) = change.region {
            let region = on_page(&core, &key, capture.page, region).await?;
            // As large on the screen as it was.
            let zoom = capture.window.w / capture.region.w;
            let window = Bounds {
                w: region.w * zoom,
                h: region.h * zoom,
                ..capture.window
            };
            marks
                .set_capture_region(&capture.id, region, window)
                .await
                .map_err(explain)?;
        }
        if let Some(name) = change.name.and_then(unless_empty) {
            marks
                .rename_capture(&capture.id, &name)
                .await
                .map_err(explain)?;
        }
        if let Some(is_hidden) = change.is_hidden {
            marks
                .set_capture_visible(&capture.id, !is_hidden)
                .await
                .map_err(explain)?;
        }
        Ok(format!("Changed the capture {} of {key}.", capture.id))
    }

    #[tool(
        description = "Delete one highlight, sticky note, text box or capture for good. Only when the user asks for it.",
        annotations(
            title = "Delete a mark",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn delete_mark(
        &self,
        Parameters(MarkOnly { paper, mark }): Parameters<MarkOnly>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, paper).await?;
        let marks = core.marks();
        let highlights = marks.highlights(&key).await.map_err(explain)?.items;
        let text_boxes = marks.text_boxes(&key).await.map_err(explain)?;
        let what = if highlights.iter().any(|highlight| highlight.id == mark) {
            marks.delete_highlight(&mark).await.map_err(explain)?;
            "highlight"
        } else if note_of(&core, &key, &mark).await.is_ok() {
            marks.delete_note(&mark).await.map_err(explain)?;
            "note"
        } else if text_boxes.iter().any(|text_box| text_box.id == mark) {
            marks.delete_text_box(&mark).await.map_err(explain)?;
            "text box"
        } else if captures(&core, &key).await?.iter().any(|c| c.id == mark) {
            marks.delete_capture(&mark).await.map_err(explain)?;
            "capture"
        } else {
            return Err(format!(
                "{key} has no mark {mark}. get_marks lists its marks."
            ));
        };
        Ok(format!("Deleted the {what} {mark} of {key}."))
    }

    #[tool(
        description = "Add a work to the reference list of a paper, for one the list lacks.",
        annotations(
            title = "Add a reference",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn add_reference(
        &self,
        Parameters(new): Parameters<ReferenceNew>,
    ) -> Result<String, String> {
        let title = unless_empty(new.title).ok_or("The reference has no title.")?;
        let core = open(true).await?;
        let key = held(&core, new.paper).await?;
        let project = project_with(&core, new.project, &key).await?;
        let pages = new.cited_on_pages.unwrap_or_default();
        if !pages.trim().is_empty() {
            let count = core.pdf().page_sizes(&key).await.map_err(explain)?.len() as i32;
            let check = core.references().check_notation(&pages, count);
            if !check.ok {
                return Err(check.message.unwrap_or_default());
            }
        }
        let reference = core
            .references()
            .add(NewReference {
                project_id: project.id,
                paper_key: key.clone(),
                title,
                authors: authors_from(new.authors),
                year: new.year,
                openalex_id: None,
                doi: new.doi.and_then(unless_empty),
                page_notation: pages.trim().to_owned(),
            })
            .await
            .map_err(explain)?;
        Ok(format!(
            "Added the reference {} to the list of {key} in the project \"{}\".",
            reference.id, project.name
        ))
    }

    #[tool(
        description = "Correct an entry of the reference list of a paper, or hide it. What is left out stays as it is.",
        annotations(
            title = "Change a reference",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn change_reference(
        &self,
        Parameters(change): Parameters<ReferenceChange>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, change.paper).await?;
        let project = project_with(&core, change.project, &key).await?;
        let old = reference_of(&core, &project, &key, &change.reference).await?;
        let references = core.references();
        if let Some(pages) = change.cited_on_pages {
            let count = core.pdf().page_sizes(&key).await.map_err(explain)?.len() as i32;
            references
                .set_page_notation(&old.id, &pages, count)
                .await
                .map_err(explain)?;
        }
        let is_edited = change.title.is_some()
            || change.authors.is_some()
            || change.year.is_some()
            || change.doi.is_some();
        if is_edited {
            let edit = ReferenceEdit {
                title: change.title.and_then(unless_empty).unwrap_or(old.title),
                authors: change.authors.map_or(old.authors, authors_from),
                year: change.year.or(old.year),
                openalex_id: old.openalex_id,
                doi: change.doi.map_or(old.doi, unless_empty),
            };
            references.edit(&old.id, edit).await.map_err(explain)?;
        }
        if let Some(is_hidden) = change.is_hidden {
            references
                .set_hidden(&old.id, is_hidden)
                .await
                .map_err(explain)?;
        }
        Ok(format!("Changed the reference {} of {key}.", old.id))
    }

    #[tool(
        description = "Delete an entry from the reference list of a paper for good. To only take it out of sight, hide it with change_reference. Only when the user asks for it.",
        annotations(
            title = "Delete a reference",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn delete_reference(
        &self,
        Parameters(ReferenceOnly {
            paper,
            project,
            reference,
        }): Parameters<ReferenceOnly>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, paper).await?;
        let project = project_with(&core, project, &key).await?;
        let old = reference_of(&core, &project, &key, &reference).await?;
        core.references().delete(&old.id).await.map_err(explain)?;
        Ok(format!(
            "Deleted the reference \"{}\" from the list of {key}.",
            old.title
        ))
    }

    #[tool(
        description = "Change a project: its name, status or tags, and what is known of its main paper. What is left out stays as it is. Projects cannot be made here, the user makes them in Underscore.",
        annotations(
            title = "Change a project",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn change_project(
        &self,
        Parameters(change): Parameters<ProjectChange>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let project = project_of(&core, change.project).await?;
        let projects = core.projects();
        let is_edited = change.name.is_some()
            || change.authors.is_some()
            || change.year.is_some()
            || change.venue.is_some()
            || change.doi.is_some()
            || change.arxiv_id.is_some();
        if is_edited {
            let old = projects.details(&project.id).await.map_err(explain)?;
            let details = ProjectDetails {
                title: change.name.unwrap_or(old.title),
                authors: change.authors.unwrap_or(old.authors),
                year: change.year.or(old.year),
                venue: change.venue.or(old.venue),
                doi: change.doi.or(old.doi),
                arxiv_id: change.arxiv_id.or(old.arxiv_id),
                openalex_id: old.openalex_id,
            };
            projects
                .edit(&project.id, &details)
                .await
                .map_err(explain)?;
        }
        if let Some(names) = change.tags {
            let known = core.tags().list().await.map_err(explain)?;
            let mut ids = Vec::new();
            for name in names {
                ids.push(match known.iter().find(|tag| tag.name == name.trim()) {
                    Some(tag) => tag.id.clone(),
                    None => core.tags().create(&name).await.map_err(explain)?.id,
                });
            }
            projects
                .set_tags(&project.id, &ids)
                .await
                .map_err(explain)?;
        }
        if let Some(status) = change.status {
            let status = match status {
                Status::Planned => ProjectStatus::Planned,
                Status::Reading => ProjectStatus::Reading,
                Status::Done => ProjectStatus::Done,
            };
            projects
                .set_status(&project.id, status)
                .await
                .map_err(explain)?;
        }
        Ok(format!("Changed the project {}.", project.id))
    }

    #[tool(
        description = "Delete a project for good, with its tabs, reference lists and captures. The PDFs, the highlights and the notes of its papers stay. Only when the user asks for this project by name.",
        annotations(
            title = "Delete a project",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn delete_project(
        &self,
        Parameters(ProjectOnly { project }): Parameters<ProjectOnly>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let project = project_of(&core, Some(project)).await?;
        core.projects().delete(&project.id).await.map_err(explain)?;
        Ok(format!("Deleted the project \"{}\".", project.name))
    }

    #[tool(
        description = "Rename a tag. Which tags a project has is changed with change_project.",
        annotations(
            title = "Rename a tag",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn rename_tag(
        &self,
        Parameters(TagChange { tag, new_name }): Parameters<TagChange>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let id = tag_of(&core, &tag).await?;
        core.tags().rename(&id, &new_name).await.map_err(explain)?;
        Ok(format!("The tag \"{tag}\" is now \"{}\".", new_name.trim()))
    }

    #[tool(
        description = "Delete a tag for good. Its projects stay, without it. Only when the user asks for it.",
        annotations(
            title = "Delete a tag",
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn delete_tag(
        &self,
        Parameters(TagOnly { tag }): Parameters<TagOnly>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let id = tag_of(&core, &tag).await?;
        core.tags().delete(&id).await.map_err(explain)?;
        Ok(format!("Deleted the tag \"{tag}\"."))
    }

    #[tool(
        description = "Open a paper in a tab of a project and make it the active one, or only make it active when a tab has it already. The PDF has to be held, see fetch_paper.",
        annotations(
            title = "Open a paper in a tab",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn open_tab(
        &self,
        Parameters(TabOnly { project, paper }): Parameters<TabOnly>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let key = held(&core, Some(paper)).await?;
        let project = project_of(&core, project).await?;
        core.projects()
            .open_tab(&project.id, &key)
            .await
            .map_err(explain)?;
        Ok(format!(
            "{key} is the active tab of the project \"{}\".",
            project.name
        ))
    }

    #[tool(
        description = "Close the tab of a paper. The paper, its marks and its reference list stay. The main paper of a project cannot be closed.",
        annotations(
            title = "Close a tab",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn close_tab(
        &self,
        Parameters(TabOnly { project, paper }): Parameters<TabOnly>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let project = project_with(&core, project, &paper).await?;
        let tab = tab_of(&core, &project, &paper).await?;
        core.projects()
            .close_tab(&project.id, &tab.id)
            .await
            .map_err(explain)?;
        Ok(format!(
            "Closed the tab of {paper} in the project \"{}\".",
            project.name
        ))
    }

    #[tool(
        description = "Name the tab of a paper. The tab of the main paper is called what the project is, see change_project.",
        annotations(
            title = "Name a tab",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = false
        )
    )]
    async fn rename_tab(
        &self,
        Parameters(TabName {
            project,
            paper,
            name,
        }): Parameters<TabName>,
    ) -> Result<String, String> {
        let core = open(true).await?;
        let project = project_with(&core, project, &paper).await?;
        let tab = tab_of(&core, &project, &paper).await?;
        core.projects()
            .rename_tab(&project.id, &tab.id, &name)
            .await
            .map_err(explain)?;
        Ok(format!("Named the tab of {paper}."))
    }

    #[tool(
        description = "Write a new PDF of a paper with its highlights and notes in it, hidden ones too. The paper in the library stays as it is.",
        annotations(
            title = "Export a PDF",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = false,
            open_world_hint = false
        )
    )]
    async fn export_pdf(
        &self,
        Parameters(ExportTo {
            paper,
            path,
            in_layer,
        }): Parameters<ExportTo>,
    ) -> Result<String, String> {
        let is_pdf = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if !path.is_absolute() || !is_pdf {
            return Err("The path has to be a whole one and end in .pdf.".to_owned());
        }
        if path.exists() {
            return Err(format!("{} is there already.", path.display()));
        }
        let core = open(false).await?;
        let key = held(&core, paper).await?;
        let mode = if in_layer {
            ExportMode::Ocg
        } else {
            ExportMode::Flatten
        };
        let done = core
            .export()
            .export_pdf(&key, &path, mode)
            .await
            .map_err(explain)?;
        Ok(format!(
            "Wrote {} with {} highlights, {} notes and {} text boxes.",
            done.destination, done.highlights, done.notes, done.text_boxes
        ))
    }

    #[tool(
        description = "Download the PDF of a work from an open-access copy into the library, so that it can be read here. For a work of get_references that has a key and whose PDF is not held. Uses the user's OpenAlex key and its daily budget, so only for papers the user wants. Works without an open copy cannot be fetched.",
        annotations(
            title = "Download a paper",
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn fetch_paper(
        &self,
        Parameters(FetchOnly { paper }): Parameters<FetchOnly>,
    ) -> Result<String, String> {
        let core = open_online().await?;
        let fetched = core
            .fetch()
            .fetch_reference(&paper)
            .await
            .map_err(explain)?;
        match fetched {
            FetchOutcome::Fetched { .. } => Ok(format!(
                "Downloaded {paper}. read_pages reads it, open_tab opens it in a project."
            )),
            FetchOutcome::AlreadyHeld => Ok(format!("The PDF of {paper} is held already.")),
            FetchOutcome::InFlight => Err(format!("{paper} is being downloaded already.")),
            FetchOutcome::NoOa { reason, .. } => Err(match reason {
                NoOaReason::WorkIsClosed => format!("{paper} has no open-access copy."),
                NoOaReason::NoOaLocationCarriesAPdfUrl => {
                    format!("{paper} is open access, but OpenAlex knows no address of a PDF.")
                }
            }),
            FetchOutcome::Failed { job, .. } => Err(format!(
                "No PDF of {paper} could be downloaded: {}",
                job.last_error.unwrap_or_default()
            )),
        }
    }
}
