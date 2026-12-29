//! Every box and point is in PDF points with a top-left origin and y down, as the reader draws
//! them. PDF itself counts y upwards: reading the file and writing the export flip it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

/// The visible box of a page and its rotation, for mapping PDF user space to page-local points
/// with a top-left origin.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Frame {
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
    pub top: f64,
    /// Clockwise, one of 0, 90, 180 and 270.
    pub rotation: i64,
}

impl Frame {
    pub fn point(&self, x: f64, y: f64) -> Point {
        let (x, y) = match self.rotation {
            90 => (y - self.bottom, x - self.left),
            180 => (self.right - x, y - self.bottom),
            270 => (self.top - y, self.right - x),
            _ => (x - self.left, self.top - y),
        };
        Point { x, y }
    }

    pub fn bounds(&self, rect: [f64; 4]) -> Bounds {
        let (a, b) = (self.point(rect[0], rect[1]), self.point(rect[2], rect[3]));
        Bounds {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            w: (a.x - b.x).abs(),
            h: (a.y - b.y).abs(),
        }
    }
}

/// One page's dimensions in PDF points. `page` is 1-based.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PageSize {
    pub page: i32,
    pub width: f64,
    pub height: f64,
}

/// The gap between two pages in document space, in points, so it scales with zoom.
pub const PAGE_GAP_PT: f64 = 16.0;

impl Bounds {
    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.w.is_finite() && self.h.is_finite()
    }

    pub fn center(&self) -> Point {
        Point {
            x: self.x + self.w / 2.0,
            y: self.y + self.h / 2.0,
        }
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }

    /// The part inside another box, when there is any.
    pub fn intersection(&self, other: &Bounds) -> Option<Bounds> {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.w).min(other.x + other.w);
        let bottom = (self.y + self.h).min(other.y + other.h);
        (left < right && top < bottom).then_some(Bounds {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        })
    }

    pub fn union(&self, other: &Bounds) -> Bounds {
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        let right = (self.x + self.w).max(other.x + other.w);
        let bottom = (self.y + self.h).max(other.y + other.h);
        Bounds {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        }
    }
}

impl Point {
    pub fn is_finite(&self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PageBox {
    pub page: i32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentMetrics {
    pub column_width: f64,
    pub height: f64,
    pub pages: Vec<PageBox>,
}

/// Where a document-space point lands: the page it belongs to and the page-local point,
/// which lies outside the page's own box when the point is in a gap or a margin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub page: i32,
    pub point: Point,
    pub on_page: bool,
}

impl DocumentMetrics {
    /// Built from the pages in order. The pages must be `1..=n` in order for the result to
    /// be a coordinate system; callers pass PDFium's own list, which always is.
    pub fn new(pages: &[PageSize], gap: f64) -> DocumentMetrics {
        let column_width = pages.iter().fold(0.0_f64, |m, p| m.max(p.width));
        let mut boxes = Vec::with_capacity(pages.len());
        let mut top = 0.0;
        for p in pages {
            boxes.push(PageBox {
                page: p.page,
                x: (column_width - p.width) / 2.0,
                y: top,
                w: p.width,
                h: p.height,
            });
            top += p.height + gap;
        }
        DocumentMetrics {
            column_width,
            height: (top - gap).max(0.0),
            pages: boxes,
        }
    }

    pub fn page_box(&self, page: i32) -> Option<&PageBox> {
        self.pages.iter().find(|b| b.page == page)
    }

    /// The nearest page by vertical band distance; a tie goes to the lower page number.
    pub fn document_to_page(&self, point: Point) -> Option<Placed> {
        let mut best: Option<&PageBox> = None;
        let mut best_distance = f64::INFINITY;
        for b in &self.pages {
            let distance = if point.y < b.y {
                b.y - point.y
            } else if point.y > b.y + b.h {
                point.y - (b.y + b.h)
            } else {
                0.0
            };
            if distance < best_distance {
                best_distance = distance;
                best = Some(b);
            }
        }
        let b = best?;
        Some(Placed {
            page: b.page,
            point: Point {
                x: point.x - b.x,
                y: point.y - b.y,
            },
            on_page: best_distance == 0.0 && point.x >= b.x && point.x <= b.x + b.w,
        })
    }
}

/// How much two quads' vertical intervals must overlap, as a fraction of the shorter one's height, to count as one text line.
pub const QUAD_LINE_OVERLAP: f64 = 0.5;

pub(crate) fn same_text_line(a: &Bounds, b: &Bounds) -> bool {
    let overlap = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    overlap > QUAD_LINE_OVERLAP * a.h.min(b.h)
}

/// Quads in reading order regrouped to one quad per text line, so a selection stored per
/// glyph renders as clean line bands.
pub fn merge_quads_by_line(quads: &[Bounds]) -> Vec<Bounds> {
    let mut merged: Vec<Bounds> = Vec::new();
    for quad in quads {
        if let Some(open) = merged.last_mut() {
            if same_text_line(open, quad) {
                *open = open.union(quad);
                continue;
            }
        }
        merged.push(*quad);
    }
    merged
}

pub fn union_bounds(boxes: &[Bounds]) -> Option<Bounds> {
    let mut iter = boxes.iter();
    let first = *iter.next()?;
    Some(iter.fold(first, |acc, b| acc.union(b)))
}
