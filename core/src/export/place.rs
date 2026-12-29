//! The PDFium pass of an export: mark checks and note text layout with real glyph metrics.

use super::font::NoteFont;
use super::{ExportMark, HIGHLIGHT_ALPHA};
use crate::error::CoreError;
use crate::geometry::{Bounds, Point};
use crate::marks::Nib;
use crate::pdf::engine::pdf_err;
use pdfium_render::prelude::*;
use std::path::Path;
use ttf_parser::Face;

/// The height of a line of note text, in font sizes.
const NOTE_LINE_HEIGHT: f32 = 1.35;
const NOTE_PAD_X_PT: f32 = 6.0;
const NOTE_PAD_Y_PT: f32 = 4.0;
pub(crate) const HAIRLINE_PT: f32 = 1.0;
pub(crate) const NOTE_BORDER: PdfColor = PdfColor::new(0, 0, 0, 89);
const NOTE_TEXT: PdfColor = PdfColor::new(0, 0, 0, 255);

/// Where the top left corner of the visible page is in PDF user space, which counts y upwards.
#[derive(Clone, Copy)]
struct Corner {
    left: f32,
    top: f32,
}

impl Corner {
    fn point(self, p: &Point) -> (f32, f32) {
        (self.left + p.x as f32, self.top - p.y as f32)
    }

    fn rect(self, b: &Bounds) -> PdfRect {
        PdfRect::new(
            PdfPoints::new(self.top - (b.y + b.h) as f32),
            PdfPoints::new(self.left + b.x as f32),
            PdfPoints::new(self.top - b.y as f32),
            PdfPoints::new(self.left + (b.x + b.w) as f32),
        )
    }
}

pub(crate) fn parse_fill(hex: &str, alpha: f32) -> Result<PdfColor, CoreError> {
    let digits = hex.strip_prefix('#').unwrap_or(hex);
    if digits.len() != 6 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(CoreError::InvalidInput(format!(
            "mark color {hex:?} is not a #RRGGBB hex"
        )));
    }
    let channel = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).unwrap_or(0);
    Ok(PdfColor::new(
        channel(0),
        channel(2),
        channel(4),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    ))
}

/// Refuses note text the font cannot draw.
fn check_note_text(
    font: &NoteFont,
    face: &Face<'_>,
    title: &str,
    body: &str,
) -> Result<(), CoreError> {
    let mut text = title.chars().chain(body.chars());
    match text.find(|ch| !matches!(ch, '\n' | '\r') && face.glyph_index(*ch).is_none()) {
        Some(letter) => Err(CoreError::MissingLetter {
            note: title.to_owned(),
            letter,
            font: font.name.to_string(),
        }),
        None => Ok(()),
    }
}

fn check_page_geometry(page_number: i32, page: &PdfPage) -> Result<(), CoreError> {
    let rotation = page.rotation().map_err(pdf_err)?;
    if rotation != PdfPageRenderRotation::None {
        return Err(CoreError::UnsupportedPage {
            page: page_number,
            reason: format!("carries a nonzero /Rotate ({rotation:?})"),
        });
    }
    let media = page.boundaries().media().map_err(pdf_err)?.bounds;
    let (left, bottom) = (media.left().value, media.bottom().value);
    if left != 0.0 || bottom != 0.0 {
        return Err(CoreError::UnsupportedPage {
            page: page_number,
            reason: format!(
                "has a /MediaBox whose origin is ({left}, {bottom}) rather than (0, 0)"
            ),
        });
    }
    Ok(())
}

fn check_box_on_page(page: i32, page_w: f32, page_h: f32, b: &Bounds) -> Result<(), CoreError> {
    if !b.is_finite() {
        return Err(CoreError::InvalidInput(format!(
            "a mark box on page {page} is not finite"
        )));
    }
    let (x, y, w, h) = (b.x as f32, b.y as f32, b.w as f32, b.h as f32);
    if x < -0.01 || y < -0.01 || x + w > page_w + 0.01 || y + h > page_h + 0.01 {
        return Err(CoreError::InvalidInput(format!(
            "a mark box is outside page {page} ({page_w} x {page_h} points)"
        )));
    }
    Ok(())
}

fn check_point_on_page(page: i32, page_w: f32, page_h: f32, p: &Point) -> Result<(), CoreError> {
    check_box_on_page(
        page,
        page_w,
        page_h,
        &Bounds {
            x: p.x,
            y: p.y,
            w: 0.0,
            h: 0.0,
        },
    )
}

/// One drawing operation for the writer, already in PDF user space.
pub(crate) enum PdfDraw {
    Highlight {
        rect: PdfRect,
        fill: PdfColor,
    },
    Freeform {
        points: Vec<(f32, f32)>,
        weight: f32,
        nib: Nib,
        stroke: PdfColor,
    },
    NoteCard {
        rect: PdfRect,
        fill: PdfColor,
        clip: PdfRect,
    },
    NoteText {
        x: f32,
        baseline: f32,
        text: String,
        size_pt: f32,
        fill: PdfColor,
        clip: PdfRect,
    },
    PrintedNote {
        page: u32,
        rect: PdfRect,
        clip: PdfRect,
    },
}

pub(crate) struct PageDraw {
    pub(crate) page_number: i32,
    pub(crate) draws: Vec<PdfDraw>,
}

fn note_lines(title: &str, body: &str) -> Vec<String> {
    let mut lines = vec![title.to_owned()];
    if !body.is_empty() {
        lines.extend(
            body.split('\n')
                .map(|l| l.trim_end_matches('\r').to_owned()),
        );
    }
    lines
}

fn needs_note_font(marks: &[ExportMark]) -> bool {
    marks.iter().any(|m| match m {
        ExportMark::StickyNote {
            title,
            body,
            printed_on: None,
            ..
        } => note_lines(title, body).iter().any(|l| !l.is_empty()),
        ExportMark::TextBox { printed_on, .. } => printed_on.is_none(),
        _ => false,
    })
}

fn measure_text(scratch: &mut PdfPageTextObject<'_>, text: &str) -> Result<f32, CoreError> {
    if text.is_empty() {
        return Ok(0.0);
    }
    scratch.set_text(text).map_err(pdf_err)?;
    let bounds = scratch.bounds().map_err(pdf_err)?;
    Ok(bounds.right().value - bounds.left().value)
}

fn wrap_paragraph(
    scratch: &mut PdfPageTextObject<'_>,
    paragraph: &str,
    max_w: f32,
) -> Result<Vec<String>, CoreError> {
    if paragraph.is_empty() || max_w <= 0.0 {
        return Ok(vec![paragraph.to_owned()]);
    }
    let mut lines: Vec<String> = Vec::new();
    let mut words = paragraph.split(' ');
    let mut current = words.next().unwrap_or_default().to_owned();
    loop {
        while measure_text(scratch, &current)? > max_w && current.chars().count() > 1 {
            let total = current.chars().count();
            let (mut low, mut high) = (1usize, total - 1);
            while low < high {
                let mid = (low + high).div_ceil(2);
                let prefix: String = current.chars().take(mid).collect();
                if measure_text(scratch, &prefix)? <= max_w {
                    low = mid;
                } else {
                    high = mid - 1;
                }
            }
            lines.push(current.chars().take(low).collect());
            current = current.chars().skip(low).collect();
        }
        let Some(word) = words.next() else { break };
        let is_indent = current.trim_start().is_empty();
        let longer = format!("{current} {word}");
        if is_indent || measure_text(scratch, &longer)? <= max_w {
            current = longer;
        } else {
            lines.push(std::mem::replace(&mut current, word.to_owned()));
        }
    }
    lines.push(current);
    Ok(lines)
}

/// Lays paragraphs out in a box, as far as it is on the paper.
fn record_text(
    page: &mut PdfPage<'_>,
    paper: &Bounds,
    corner: Corner,
    (font, size_pt): (PdfFontToken, f32),
    inner: &Bounds,
    (paragraphs, fill): (Vec<String>, PdfColor),
    draws: &mut Vec<PdfDraw>,
) -> Result<(), CoreError> {
    let line_pt = size_pt * NOTE_LINE_HEIGHT;
    let Some(visible) = inner.intersection(paper) else {
        return Ok(());
    };
    let (sx, sy) = corner.point(&Point {
        x: inner.x,
        y: inner.y + size_pt as f64,
    });
    let mut object = page
        .objects_mut()
        .create_text_object(
            PdfPoints::new(sx),
            PdfPoints::new(sy),
            " ",
            font,
            PdfPoints::new(size_pt),
        )
        .map_err(pdf_err)?;
    object.set_fill_color(fill).map_err(pdf_err)?;
    let scratch = object
        .as_text_object_mut()
        .ok_or_else(|| CoreError::Pdf("the measurement object is not a text object".to_owned()))?;
    let clip = corner.rect(&visible);
    let mut row = 0usize;
    'paragraphs: for paragraph in paragraphs {
        for line in wrap_paragraph(scratch, &paragraph, inner.w as f32)? {
            let top_down = inner.y as f32 + row as f32 * line_pt;
            if top_down >= (visible.y + visible.h) as f32 {
                break 'paragraphs;
            }
            let is_above = top_down + line_pt <= visible.y as f32;
            if !line.is_empty() && !is_above {
                let (x, baseline) = corner.point(&Point {
                    x: inner.x,
                    y: (top_down + size_pt) as f64,
                });
                draws.push(PdfDraw::NoteText {
                    x,
                    baseline,
                    text: line,
                    size_pt,
                    fill,
                    clip,
                });
            }
            row += 1;
        }
    }
    Ok(())
}

fn place_marks(
    document: &PdfDocument<'_>,
    note_font: &NoteFont,
    font: Option<PdfFontToken>,
    marks: &[ExportMark],
) -> Result<Vec<PageDraw>, CoreError> {
    let face = note_font.face()?;
    let page_count = document.pages().len();
    let mut page_numbers: Vec<i32> = Vec::new();
    for mark in marks {
        if !page_numbers.contains(&mark.page()) {
            page_numbers.push(mark.page());
        }
    }
    let mut placed = Vec::new();
    for page_number in page_numbers {
        if page_number < 1 || page_number > page_count {
            return Err(CoreError::InvalidInput(format!(
                "mark page {page_number} is outside the document's {page_count} pages"
            )));
        }
        let mut page = document.pages().get(page_number - 1).map_err(pdf_err)?;
        page.set_content_regeneration_strategy(PdfPageContentRegenerationStrategy::Manual);
        check_page_geometry(page_number, &page)?;
        let page_w = page.width().value;
        let page_h = page.height().value;
        let visible = page.boundaries().bounding().map_err(pdf_err)?.bounds;
        let corner = Corner {
            left: visible.left().value,
            top: visible.top().value,
        };
        let paper = Bounds {
            x: 0.0,
            y: 0.0,
            w: page_w as f64,
            h: page_h as f64,
        };
        let mut draws = Vec::new();
        for mark in marks.iter().filter(|m| m.page() == page_number) {
            match mark {
                ExportMark::TextHighlight { quads, color, .. } => {
                    let fill = parse_fill(color, HIGHLIGHT_ALPHA)?;
                    for quad in quads {
                        check_box_on_page(page_number, page_w, page_h, quad)?;
                        draws.push(PdfDraw::Highlight {
                            rect: corner.rect(quad),
                            fill,
                        });
                    }
                }
                ExportMark::AreaHighlight { rect, color, .. } => {
                    check_box_on_page(page_number, page_w, page_h, rect)?;
                    let fill = parse_fill(color, HIGHLIGHT_ALPHA)?;
                    draws.push(PdfDraw::Highlight {
                        rect: corner.rect(rect),
                        fill,
                    });
                }
                ExportMark::FreeformHighlight {
                    path,
                    weight,
                    nib,
                    color,
                    ..
                } => {
                    if path.is_empty() {
                        return Err(CoreError::InvalidInput(
                            "a freeform highlight has an empty path".to_owned(),
                        ));
                    }
                    for point in path {
                        check_point_on_page(page_number, page_w, page_h, point)?;
                    }
                    let stroke = parse_fill(color, HIGHLIGHT_ALPHA)?;
                    let mut points: Vec<(f32, f32)> =
                        path.iter().map(|p| corner.point(p)).collect();
                    if points.len() == 1 {
                        points.push(points[0]);
                    }
                    draws.push(PdfDraw::Freeform {
                        points,
                        weight: *weight as f32,
                        nib: *nib,
                        stroke,
                    });
                }
                ExportMark::StickyNote {
                    card,
                    title,
                    body,
                    color,
                    printed_on,
                    ..
                } => {
                    if !(card.is_finite() && card.w > 0.0 && card.h > 0.0) {
                        return Err(CoreError::InvalidInput(format!(
                            "sticky note {title:?} has a card of {} x {} points, which is not a box",
                            card.w, card.h
                        )));
                    }
                    if card.intersection(&paper).is_none() {
                        continue;
                    }
                    if let Some(page) = printed_on {
                        draws.push(PdfDraw::PrintedNote {
                            page: *page,
                            rect: corner.rect(card),
                            clip: corner.rect(&paper),
                        });
                        continue;
                    }
                    check_note_text(note_font, &face, title, body)?;
                    draws.push(PdfDraw::NoteCard {
                        rect: corner.rect(card),
                        fill: parse_fill(color, 1.0)?,
                        clip: corner.rect(&paper),
                    });
                    if let Some(font) = font {
                        let inner = Bounds {
                            x: card.x + NOTE_PAD_X_PT as f64,
                            y: card.y + NOTE_PAD_Y_PT as f64,
                            w: card.w - 2.0 * NOTE_PAD_X_PT as f64,
                            h: card.h - 2.0 * NOTE_PAD_Y_PT as f64,
                        };
                        let text = (note_lines(title, body), NOTE_TEXT);
                        let font = (font, note_font.size_pt);
                        record_text(&mut page, &paper, corner, font, &inner, text, &mut draws)?;
                    }
                }
                ExportMark::TextBox {
                    rect,
                    text,
                    size_pt,
                    color,
                    printed_on,
                    ..
                } => {
                    if rect.intersection(&paper).is_none() {
                        continue;
                    }
                    if let Some(page) = printed_on {
                        draws.push(PdfDraw::PrintedNote {
                            page: *page,
                            rect: corner.rect(rect),
                            clip: corner.rect(&paper),
                        });
                        continue;
                    }
                    let first_line = text.lines().next().unwrap_or_default();
                    check_note_text(note_font, &face, first_line, text)?;
                    let fill = match color {
                        Some(color) => parse_fill(color, 1.0)?,
                        None => NOTE_TEXT,
                    };
                    if let Some(font) = font {
                        // The lines are a little longer in another font, and none may be lost.
                        let inner = Bounds {
                            h: paper.h - rect.y,
                            ..*rect
                        };
                        let text = (note_lines("", text).split_off(1), fill);
                        let font = (font, *size_pt as f32);
                        record_text(&mut page, &paper, corner, font, &inner, text, &mut draws)?;
                    }
                }
            }
        }
        placed.push(PageDraw { page_number, draws });
    }
    Ok(placed)
}

/// Places every mark, as draws per page.
pub(crate) fn place(
    pdfium: &Pdfium,
    source: &Path,
    font: &NoteFont,
    marks: &[ExportMark],
) -> Result<Vec<PageDraw>, CoreError> {
    let mut document = pdfium
        .load_pdf_from_file(source, None)
        .map_err(|e| CoreError::Pdf(format!("{}: {e}", source.display())))?;
    let token = if needs_note_font(marks) {
        Some(
            document
                .fonts_mut()
                .load_true_type_from_bytes(&font.program, true)
                .map_err(pdf_err)?,
        )
    } else {
        None
    };
    place_marks(&document, font, token, marks)
}
