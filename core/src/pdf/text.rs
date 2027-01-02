//! Glyphs clustered into the lines they were typeset on, so a selection band has one uniform
//! height per line.

use super::engine::{page_of, pdf_err};
use crate::error::CoreError;
use crate::geometry::{same_text_line, union_bounds, Bounds, Frame};
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Glyph {
    pub text: char,
    pub bounds: Bounds,
}

/// Which way a line reads on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Right,
    Down,
    Left,
    Up,
}

impl Direction {
    /// The nearest one to an angle PDFium reports, which counts clockwise.
    fn at(degrees: f32) -> Direction {
        match (degrees / 90.0).round() as i32 % 4 {
            0 => Direction::Right,
            1 => Direction::Down,
            2 => Direction::Left,
            _ => Direction::Up,
        }
    }

    /// Where a box would be if the page were turned until the line reads to the right.
    fn upright(self, b: Bounds) -> Bounds {
        let (x, y, w, h) = match self {
            Direction::Right => (b.x, b.y, b.w, b.h),
            Direction::Down => (b.y, -b.x - b.w, b.h, b.w),
            Direction::Left => (-b.x - b.w, -b.y - b.h, b.w, b.h),
            Direction::Up => (-b.y - b.h, b.x, b.h, b.w),
        };
        Bounds { x, y, w, h }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextLine {
    pub bounds: Bounds,
    pub direction: Direction,
    pub glyphs: Vec<Glyph>,
}

/// Lines as bytes, because CBOR takes a page as long as PDFium does. Each entry is a
/// number and a box: for a line its direction, then how many glyphs it has, then each of them.
#[derive(Serialize, Deserialize)]
pub(crate) struct PackedLines(#[serde(skip)] pub(super) Vec<u8>);

impl PackedLines {
    pub(crate) fn of(lines: &[TextLine]) -> PackedLines {
        let glyphs: usize = lines.iter().map(|line| line.glyphs.len()).sum();
        let mut bytes = Vec::with_capacity((lines.len() * 2 + glyphs) * 36);
        let mut put = |number: u32, b: &Bounds| {
            bytes.extend_from_slice(&number.to_le_bytes());
            for side in [b.x, b.y, b.w, b.h] {
                bytes.extend_from_slice(&side.to_le_bytes());
            }
        };
        for line in lines {
            put(line.direction as u32, &line.bounds);
            put(line.glyphs.len() as u32, &line.bounds);
            for glyph in &line.glyphs {
                put(glyph.text.into(), &glyph.bounds);
            }
        }
        PackedLines(bytes)
    }

    pub(crate) fn unpack(&self) -> Result<Vec<TextLine>, CoreError> {
        let mut entries = self.0.chunks_exact(36).map(|entry| {
            let side = |at: usize| {
                let mut side = [0; 8];
                side.copy_from_slice(&entry[at..at + 8]);
                f64::from_le_bytes(side)
            };
            let mut number = [0; 4];
            number.copy_from_slice(&entry[..4]);
            let (x, y, w, h) = (side(4), side(12), side(20), side(28));
            (u32::from_le_bytes(number), Bounds { x, y, w, h })
        });
        let incomplete = || CoreError::Pdf("the lines of the page are incomplete".to_owned());
        let mut lines = Vec::new();
        while let Some((direction, bounds)) = entries.next() {
            let direction = match direction {
                0 => Direction::Right,
                1 => Direction::Down,
                2 => Direction::Left,
                _ => Direction::Up,
            };
            let (count, _) = entries.next().ok_or_else(incomplete)?;
            let glyphs = entries.by_ref().take(count as usize);
            let glyphs: Option<Vec<Glyph>> = glyphs
                .map(|(letter, bounds)| {
                    let text = char::from_u32(letter)?;
                    Some(Glyph { text, bounds })
                })
                .collect();
            let glyphs = glyphs.filter(|glyphs| glyphs.len() == count as usize);
            lines.push(TextLine {
                bounds,
                direction,
                glyphs: glyphs.ok_or_else(incomplete)?,
            });
        }
        Ok(lines)
    }
}

impl TextLine {
    pub fn text(&self) -> String {
        text_of(&self.glyphs)
    }
}

/// How far a glyph's baseline may sit from the line's, as a fraction of the line's tallest
/// glyph box, before it starts a new line. Clears a superscript, stays under a leading step.
const BASELINE_TOL: f64 = 0.5;
/// How far a glyph's left edge may fall behind the previous glyph's left edge, as a fraction
/// of the same scale, before it starts a new line. Absorbs kerning and ligature overlap.
const X_BACK_TOL: f64 = 0.5;

struct RawGlyph {
    ch: char,
    bounds: Bounds,
    direction: Direction,
    /// Where it stands in the frame of its line, with the height of its baseline.
    upright: Bounds,
    baseline: f64,
}

struct OpenLine {
    direction: Direction,
    baseline: f64,
    scale: f64,
    left: f64,
    box_: Option<Bounds>,
    glyphs: Vec<Glyph>,
}

impl OpenLine {
    fn start(g: &RawGlyph) -> OpenLine {
        let degenerate = g.bounds.w <= 0.0 || g.bounds.h <= 0.0;
        OpenLine {
            direction: g.direction,
            baseline: g.baseline,
            scale: g.upright.h.max(0.0),
            left: g.upright.x,
            box_: (!degenerate).then_some(g.bounds),
            glyphs: vec![Glyph {
                text: g.ch,
                bounds: g.bounds,
            }],
        }
    }

    fn close(mut self) -> TextLine {
        self.glyphs.shrink_to_fit();
        TextLine {
            bounds: self.box_.unwrap_or(Bounds {
                w: 0.0,
                h: 0.0,
                ..self.glyphs[0].bounds
            }),
            direction: self.direction,
            glyphs: self.glyphs,
        }
    }
}

fn cluster_lines(raw: &[RawGlyph]) -> Vec<TextLine> {
    let mut lines = Vec::new();
    let mut open: Option<OpenLine> = None;
    for g in raw {
        if g.ch.is_control() {
            continue;
        }
        match open.as_mut() {
            None => open = Some(OpenLine::start(g)),
            Some(line) => {
                let scale = line.scale.max(g.upright.h);
                let broke = g.direction != line.direction
                    || (g.baseline - line.baseline).abs() > BASELINE_TOL * scale
                    || g.upright.x < line.left - X_BACK_TOL * scale;
                if broke {
                    let finished = std::mem::replace(line, OpenLine::start(g));
                    lines.push(finished.close());
                } else {
                    line.scale = scale;
                    line.left = g.upright.x;
                    if g.bounds.w > 0.0 && g.bounds.h > 0.0 {
                        line.box_ = Some(match &line.box_ {
                            Some(b) => b.union(&g.bounds),
                            None => g.bounds,
                        });
                    }
                    line.glyphs.push(Glyph {
                        text: g.ch,
                        bounds: g.bounds,
                    });
                }
            }
        }
    }
    if let Some(line) = open {
        lines.push(line.close());
    }
    lines
}

/// Whether anything but blanks stands on a page.
pub(crate) fn has_letters(lines: &[TextLine]) -> bool {
    let mut glyphs = lines.iter().flat_map(|line| &line.glyphs);
    glyphs.any(|glyph| !glyph.text.is_whitespace())
}

fn text_of(glyphs: &[Glyph]) -> String {
    glyphs.iter().map(|glyph| glyph.text).collect()
}

/// The text of a page, one string per printed line: a raised or lowered piece arrives as a line
/// of its own and is put back into the line it was printed in.
pub fn printed_lines(lines: &[TextLine]) -> Vec<String> {
    let text = |glyphs: Vec<&Glyph>| glyphs.iter().map(|glyph| glyph.text).collect();
    printed_glyphs(lines).into_iter().map(text).collect()
}

/// The glyphs of [`printed_lines`].
pub(crate) fn printed_glyphs(lines: &[TextLine]) -> Vec<Vec<&Glyph>> {
    let mut printed: Vec<(Direction, Bounds, Vec<&Glyph>)> = Vec::new();
    for line in lines {
        let box_ = line.direction.upright(line.bounds);
        match printed.last_mut() {
            Some((direction, open, all))
                if *direction == line.direction && same_text_line(open, &box_) =>
            {
                *open = open.union(&box_);
                all.extend(&line.glyphs);
            }
            _ => printed.push((line.direction, box_, line.glyphs.iter().collect())),
        }
    }
    printed.into_iter().map(|(_, _, glyphs)| glyphs).collect()
}

/// The text under a band of a text highlight, or `None` when the page does not say without doubt
/// what that is.
///
/// A band is as high as its line and reaches from the first selected glyph to the last. So the
/// text is the longest stretch of glyphs that gives exactly this band again.
pub fn text_of_band(lines: &[TextLine], band: Bounds) -> Option<String> {
    let mut found: Vec<String> = Vec::new();
    for direction in [
        Direction::Right,
        Direction::Down,
        Direction::Left,
        Direction::Up,
    ] {
        let band = direction.upright(band);
        let lines: Vec<&TextLine> = lines.iter().filter(|l| l.direction == direction).collect();
        for first in 0..lines.len() {
            let mut open = direction.upright(lines[first].bounds);
            for last in first..lines.len() {
                let box_ = direction.upright(lines[last].bounds);
                if last > first && !same_text_line(&open, &box_) {
                    break;
                }
                open = open.union(&box_);
                if same(open.y, band.y) && same(open.y + open.h, band.y + band.h) {
                    found.extend(stretch(&lines[first..=last], direction, band));
                }
            }
        }
    }
    let longest = found.iter().max_by_key(|text| text.len())?;
    found
        .iter()
        .all(|text| longest.contains(text.as_str()))
        .then(|| longest.clone())
}

/// Whether two lengths differ by no more than the rounding of the sums they come from.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn stretch(lines: &[&TextLine], direction: Direction, band: Bounds) -> Option<String> {
    let is_drawn = |b: &Bounds| b.w > 0.0;
    let upright = |glyph: &Glyph| direction.upright(glyph.bounds);
    let starts = |b: &Bounds| is_drawn(b) && same(b.x, band.x);
    let ends = |b: &Bounds| is_drawn(b) && same(b.x + b.w, band.x + band.w);
    // An accent or the second letter of a ligature lies within the box of its neighbour.
    let is_under = |glyph: &&Glyph| {
        let b = upright(glyph);
        !is_drawn(&b) || (b.x > band.x || starts(&b)) && (b.x + b.w < band.x + band.w || ends(&b))
    };
    let (first, last) = (&lines.first()?.glyphs, &lines.last()?.glyphs);
    let start = first.iter().position(|glyph| starts(&upright(glyph)))?;
    let start = start - first[..start].iter().rev().take_while(is_under).count();
    let end = last.iter().rposition(|glyph| ends(&upright(glyph)))? + 1;
    let end = end + last[end..].iter().take_while(is_under).count();
    let mut text = String::new();
    let mut drawn = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let from = if i == 0 { start } else { 0 };
        let to = if i + 1 == lines.len() {
            end
        } else {
            line.glyphs.len()
        };
        let glyphs = line.glyphs.get(from..to)?;
        text.push_str(&text_of(glyphs));
        drawn.extend(glyphs.iter().map(upright).filter(is_drawn));
    }
    let union = union_bounds(&drawn)?;
    (same(union.x, band.x) && same(union.x + union.w, band.x + band.w))
        .then(|| text.trim().to_owned())
}

/// A letter as tall as letters are. Accents, dots and the braces under a formula are lower.
#[derive(Serialize, Deserialize)]
pub(crate) struct Letter {
    pub(crate) x: f64,
    pub(crate) y: f64,
    /// Of its font, in points.
    pub(crate) size: f64,
}

/// The middles of the letters of a page.
pub(crate) fn page_letters(
    document: &PdfDocument<'_>,
    page_number: i32,
) -> Result<Vec<Letter>, CoreError> {
    let page = page_of(document, page_number)?;
    let frame = frame_of(&page)?;
    let text = page.text().map_err(pdf_err)?;
    let mut letters = Vec::new();
    for ch in text.chars().iter() {
        // A blank that PDFium has put between two words has no place.
        let Ok(rect) = ch.tight_bounds() else {
            continue;
        };
        let size = ch.scaled_font_size().value as f64;
        if rect.width().value <= 0.0 || (rect.height().value as f64) < size / 3.0 {
            continue;
        }
        let corners = [rect.left(), rect.bottom(), rect.right(), rect.top()];
        let bounds = frame.bounds(corners.map(|side| side.value as f64));
        letters.push(Letter {
            x: bounds.x + bounds.w / 2.0,
            y: bounds.y + bounds.h / 2.0,
            size,
        });
    }
    Ok(letters)
}

/// Of how many letters the PDF does not say which they are, so that they can be seen but not
/// copied, and how many there are. On one page, or on all.
pub(crate) fn unknown_letters(pdfium: &Pdfium, pdf: &[u8], page: Option<i32>) -> (u32, u32) {
    let bindings = pdfium.bindings();
    let (mut unknown, mut all) = (0, 0);
    // The crate has no name for this question. Each takes a null of the one before, and then there
    // are no letters.
    unsafe {
        let document = bindings.FPDF_LoadMemDocument64(pdf, None);
        let pages = match page {
            Some(page) => page - 1..page,
            None => 0..bindings.FPDF_GetPageCount(document),
        };
        for page in pages {
            let page = bindings.FPDF_LoadPage(document, page);
            let text = bindings.FPDFText_LoadPage(page);
            for at in 0..bindings.FPDFText_CountChars(text) {
                // PDFium puts blanks between words itself.
                if bindings.FPDFText_IsGenerated(text, at) != 1 {
                    all += 1;
                    unknown += u32::from(bindings.FPDFText_HasUnicodeMapError(text, at) == 1);
                }
            }
            bindings.FPDFText_ClosePage(text);
            bindings.FPDF_ClosePage(page);
        }
        bindings.FPDF_CloseDocument(document);
    }
    (unknown, all)
}

/// The lines of all pages of a document.
pub(crate) struct TextPages<'a>(&'a [Vec<TextLine>]);

impl<'a> TextPages<'a> {
    pub(crate) fn new(pages: &'a [Vec<TextLine>]) -> TextPages<'a> {
        TextPages(pages)
    }

    pub(crate) fn page_count(&self) -> i32 {
        self.0.len() as i32
    }

    pub(crate) fn lines(&self, page: i32) -> Result<&'a [TextLine], CoreError> {
        let index = usize::try_from(page - 1).ok();
        let lines = index.and_then(|index| self.0.get(index));
        lines.map(Vec::as_slice).ok_or_else(|| {
            let count = self.0.len();
            CoreError::InvalidInput(format!("page {page} is not one of the {count} pages"))
        })
    }
}

/// PDFium gives the places of letters as the PDF stores them, before the page is turned and cut.
fn frame_of(page: &PdfPage<'_>) -> Result<Frame, CoreError> {
    let visible = page.boundaries().bounding().map_err(pdf_err)?.bounds;
    let rotation = page.rotation().map_err(pdf_err)?;
    Ok(Frame {
        left: visible.left().value as f64,
        bottom: visible.bottom().value as f64,
        right: visible.right().value as f64,
        top: visible.top().value as f64,
        rotation: rotation.as_degrees() as i64,
    })
}

pub(crate) fn page_text_lines(
    document: &PdfDocument<'_>,
    page_number: i32,
) -> Result<Vec<TextLine>, CoreError> {
    let page = page_of(document, page_number)?;
    let frame = frame_of(&page)?;
    let text = page.text().map_err(pdf_err)?;
    let mut raw = Vec::new();
    for ch in text.chars().iter() {
        let Some(c) = ch.unicode_char() else { continue };
        let rect = ch.loose_bounds().map_err(pdf_err)?;
        let (origin_x, origin_y) = ch.origin().map_err(pdf_err)?;
        let (w, h) = (rect.width().value as f64, rect.height().value as f64);
        let (w, h) = match frame.rotation {
            90 | 270 => (h, w),
            _ => (w, h),
        };
        let corners = [rect.left(), rect.bottom(), rect.right(), rect.top()];
        let bounds = Bounds {
            w,
            h,
            ..frame.bounds(corners.map(|side| side.value as f64))
        };
        let origin = frame.point(origin_x.value as f64, origin_y.value as f64);
        let origin = Bounds {
            x: origin.x,
            y: origin.y,
            w: 0.0,
            h: 0.0,
        };
        let angle = ch.angle_degrees().map_err(pdf_err)?;
        let direction = Direction::at(angle + frame.rotation as f32);
        raw.push(RawGlyph {
            // PDFium reports the hyphen of a word that goes on in the next line as a control character.
            ch: if ch.is_hyphen().map_err(pdf_err)? {
                '-'
            } else {
                c
            },
            bounds,
            direction,
            upright: direction.upright(bounds),
            baseline: direction.upright(origin).y,
        });
    }
    Ok(cluster_lines(&raw))
}
