//! Highlights, sticky notes and text boxes written into a copy of the PDF, flattened or as one optional
//! content layer.

mod cards;
mod embed;
mod font;
mod place;
mod writer;

use crate::error::CoreError;
use crate::facade::Core;
use crate::geometry::{Bounds, DocumentMetrics, Point, PAGE_GAP_PT};
use crate::marks::{HighlightShape, Nib};
use crate::pdf::apart::{ask, Task};
use crate::pdf::engine::with_pdfium;
use crate::pdf::tasks::PageSizes;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Highlights are placed translucently so the text beneath stays legible.
pub const HIGHLIGHT_ALPHA: f32 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportMode {
    Flatten,
    /// Marks in an optional content group named "Underscore annotations".
    Ocg,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportOutcome {
    pub destination: String,
    pub mode: ExportMode,
    pub highlights: usize,
    pub notes: usize,
    pub text_boxes: usize,
}

/// A mark as the writer places it: page-local, top-left origin, PDF points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum ExportMark {
    TextHighlight {
        page: i32,
        quads: Vec<Bounds>,
        color: String,
    },
    AreaHighlight {
        page: i32,
        rect: Bounds,
        color: String,
    },
    FreeformHighlight {
        page: i32,
        path: Vec<Point>,
        weight: f64,
        nib: Nib,
        color: String,
    },
    StickyNote {
        page: i32,
        /// May reach past the page, where it is cut off.
        card: Bounds,
        title: String,
        body: String,
        color: String,
        /// The page of the printed notes that shows it.
        printed_on: Option<u32>,
    },
    TextBox {
        page: i32,
        /// May reach past the page, where it is cut off.
        rect: Bounds,
        text: String,
        size_pt: f64,
        /// `None` is black.
        color: Option<String>,
        printed_on: Option<u32>,
    },
}

/// Notes and text boxes as the reader shows them, printed into one PDF.
#[derive(Debug, Clone)]
pub struct PrintedNotes {
    pub pdf: Vec<u8>,
    /// The note or text box on each page, in its top left corner and in its own size.
    pub ids: Vec<String>,
}

/// Writes the copy.
#[derive(Serialize, Deserialize)]
pub(crate) struct WriteCopy {
    source: PathBuf,
    destination: PathBuf,
    marks: Vec<ExportMark>,
    /// The PostScript name of an installed one.
    font: Option<String>,
    size_pt: f32,
    /// The pages of [`PrintedNotes`], empty without them.
    #[serde(with = "crate::util::b64")]
    printed: Vec<u8>,
    layered: bool,
}

impl Task for WriteCopy {
    type Answer = ();

    fn run(self) -> Result<(), CoreError> {
        let font = font::note_font(self.font.as_deref(), self.size_pt);
        with_pdfium(|pdfium| {
            let placed = place::place(pdfium, &self.source, &font, &self.marks)?;
            let notes = Some(self.printed.as_slice()).filter(|pdf| !pdf.is_empty());
            writer::write(
                &self.source,
                &self.destination,
                &placed,
                &font,
                notes,
                self.layered,
            )
        })
    }
}

impl ExportMark {
    pub(crate) fn page(&self) -> i32 {
        match self {
            ExportMark::TextHighlight { page, .. }
            | ExportMark::AreaHighlight { page, .. }
            | ExportMark::FreeformHighlight { page, .. }
            | ExportMark::StickyNote { page, .. }
            | ExportMark::TextBox { page, .. } => *page,
        }
    }
}

pub use font::InstalledFont;

pub struct Export<'a> {
    core: &'a Core,
}

async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, CoreError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| CoreError::Io(e.to_string()))
}

impl Core {
    pub fn export(&self) -> Export<'_> {
        Export { core: self }
    }
}

impl Export<'_> {
    /// The installed fonts note text can be exported in.
    pub async fn fonts(&self) -> Result<Vec<InstalledFont>, CoreError> {
        off_thread(font::installed).await
    }

    /// Writes the paper's PDF with every highlight, sticky note and text box to `destination`. Hidden
    /// marks are included: hiding is viewer decluttering, not deletion. Refuses to write onto
    /// the paper itself, onto a rotated or offset page, or with note text the chosen font
    /// cannot draw.
    pub async fn export_pdf(
        &self,
        paper_key: &str,
        destination: &Path,
        mode: ExportMode,
    ) -> Result<ExportOutcome, CoreError> {
        self.export_pdf_with(paper_key, destination, mode, None)
            .await
    }

    /// Like [`Self::export_pdf`], with the notes that were printed as they were printed. The text
    /// of the others is written in the chosen font.
    pub async fn export_pdf_with(
        &self,
        paper_key: &str,
        destination: &Path,
        mode: ExportMode,
        printed: Option<PrintedNotes>,
    ) -> Result<ExportOutcome, CoreError> {
        let highlights = self.core.marks().highlights(paper_key).await?.items;
        let notes = self.core.marks().notes(paper_key).await?;
        let text_boxes = self.core.marks().text_boxes(paper_key).await?;
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let source = library.layout.require_held(keys.now(paper_key))?;
        if crate::papers::fs::same_file(&source, destination) {
            return Err(CoreError::ExportDestinationIsSource(format!(
                "{} is the paper being exported, so nothing was written: overwriting it would destroy the \
                 only copy of that PDF and, for a provisional paper, break its key",
                destination.display()
            )));
        }
        let settings = self.core.settings().get().await?;
        let palette = settings.palette;
        let pages = ask(PageSizes {
            path: source.clone(),
        })
        .await?;
        let metrics = DocumentMetrics::new(&pages, PAGE_GAP_PT);
        let mut marks: Vec<ExportMark> = Vec::with_capacity(highlights.len() + notes.len());
        for h in &highlights {
            let color = palette.color(h.color_id).to_owned();
            marks.push(match &h.shape {
                HighlightShape::Text { quads } => ExportMark::TextHighlight {
                    page: h.page,
                    quads: quads.clone(),
                    color,
                },
                HighlightShape::Area { rect } => ExportMark::AreaHighlight {
                    page: h.page,
                    rect: *rect,
                    color,
                },
                HighlightShape::Freeform { path, pen } => ExportMark::FreeformHighlight {
                    page: h.page,
                    path: path.clone(),
                    weight: pen.weight,
                    nib: pen.nib,
                    color,
                },
            });
        }
        let printed_on = |id: &str| {
            let ids = &printed.as_ref()?.ids;
            let page = (1..).zip(ids).find(|(_, printed)| *printed == id);
            page.map(|(page, _)| page)
        };
        for b in &text_boxes {
            marks.push(ExportMark::TextBox {
                page: b.page,
                rect: b.rect,
                text: b.text.clone(),
                size_pt: b.size_pt,
                color: b.color.clone(),
                printed_on: printed_on(&b.id),
            });
        }
        for n in &notes {
            let Some(placed) = metrics.document_to_page(Point { x: n.x, y: n.y }) else {
                continue;
            };
            marks.push(ExportMark::StickyNote {
                page: placed.page,
                card: Bounds {
                    x: placed.point.x,
                    y: placed.point.y,
                    w: n.w,
                    h: n.h,
                },
                title: n.title.clone(),
                body: n.body.clone(),
                color: palette.color(n.color_id).to_owned(),
                printed_on: printed_on(&n.id),
            });
        }
        let copy = WriteCopy {
            source,
            destination: destination.to_path_buf(),
            marks,
            font: settings.export_font,
            size_pt: settings.note_font_pt as f32,
            printed: printed.map(|printed| printed.pdf).unwrap_or_default(),
            layered: mode == ExportMode::Ocg,
        };
        ask(copy).await?;
        Ok(ExportOutcome {
            destination: destination.to_string_lossy().into_owned(),
            mode,
            highlights: highlights.len(),
            notes: notes.len(),
            text_boxes: text_boxes.len(),
        })
    }
}
