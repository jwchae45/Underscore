//! Tells which of the pictures and tables on a page belong to which caption.

use crate::extraction::{caption_on, FloatKind};
use crate::geometry::Bounds;
use crate::pdf::text::{printed_lines, TextLine};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum RegionKind {
    Picture,
    Table,
    Caption,
    /// The model takes some captions for it.
    Text,
}

/// A part of a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Region {
    pub kind: RegionKind,
    pub bounds: Bounds,
}

/// A figure or a table on its page.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FloatArea {
    pub kind: FloatKind,
    /// As it is printed, such as `Figure 3`.
    pub label: String,
    /// The rest of the first line of the caption.
    pub start: String,
    /// Where it starts, or its caption when `bounds` is not known.
    pub y: f64,
    /// With its caption. `None` when the captions of the page do not tell what belongs to which.
    pub bounds: Option<Bounds>,
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Above,
    Below,
}

struct Caption {
    kind: FloatKind,
    label: String,
    start: String,
    bounds: Bounds,
}

/// The captions of one kind stand on the same side of what they name on the whole page. Of the
/// ways to place them, the one counts that gives something to each caption and leaves the least
/// over. No caption has an area when two ways are as good, or none gives each caption something.
pub(super) fn areas(regions: &[Region], lines: &[TextLine]) -> Vec<FloatArea> {
    let (mut captions, mut texts, mut bodies) = (Vec::new(), Vec::new(), Vec::new());
    for region in regions {
        match region.kind {
            RegionKind::Caption => captions.push(region),
            RegionKind::Text => texts.push(region),
            RegionKind::Picture | RegionKind::Table => bodies.push(region),
        }
    }
    let mut named: Vec<Caption> = captions.iter().filter_map(|c| caption(c, lines)).collect();
    for text in texts.into_iter().filter_map(|text| caption(text, lines)) {
        if !named.iter().any(|caption| caption.label == text.label) {
            named.push(text);
        }
    }
    let has = |kind| named.iter().any(|caption| caption.kind == kind);
    let sides = |kind| match has(kind) {
        true => &[Side::Above, Side::Below][..],
        false => &[Side::Below][..],
    };
    let mut best: Option<(usize, Vec<Vec<Bounds>>)> = None;
    let mut is_only = true;
    for figures in sides(FloatKind::Figure) {
        for tables in sides(FloatKind::Table) {
            let side = |kind| match kind {
                FloatKind::Figure => *figures,
                FloatKind::Table => *tables,
            };
            let mut owned = vec![Vec::new(); named.len()];
            for body in &bodies {
                if let Some(owner) = owner(body, &named, side) {
                    owned[owner].push(body.bounds);
                }
            }
            if owned.iter().any(Vec::is_empty) {
                continue;
            }
            let count = owned.iter().map(Vec::len).sum();
            match &best {
                Some((most, _)) if count < *most => {}
                Some((most, _)) if count == *most => is_only = false,
                _ => (best, is_only) = (Some((count, owned)), true),
            }
        }
    }
    let Some((_, owned)) = best.filter(|_| is_only) else {
        let without_area = |caption: Caption| FloatArea {
            kind: caption.kind,
            label: caption.label,
            start: caption.start,
            y: caption.bounds.y,
            bounds: None,
        };
        return named.into_iter().map(without_area).collect();
    };
    let area = |(caption, bodies): (Caption, Vec<Bounds>)| {
        let whole = bodies.iter().fold(caption.bounds, |a, b| a.union(b));
        // The names of the parts of a figure, such as "(a) Loss", are captions too.
        let parts = captions.iter().map(|part| part.bounds);
        let parts = parts.filter(|part| whole.contains(part.center()));
        let bounds = parts.fold(whole, |a, b| a.union(&b));
        FloatArea {
            kind: caption.kind,
            label: caption.label,
            start: caption.start,
            y: bounds.y,
            bounds: Some(bounds),
        }
    };
    named.into_iter().zip(owned).map(area).collect()
}

fn caption(region: &Region, lines: &[TextLine]) -> Option<Caption> {
    let mut inside: Vec<&TextLine> = lines
        .iter()
        .filter(|line| region.bounds.contains(line.bounds.center()))
        .collect();
    inside.sort_by(|a, b| a.bounds.y.total_cmp(&b.bounds.y));
    let mut inside = inside.into_iter();
    let (kind, label, mut start) = caption_on(inside.next()?, region.kind == RegionKind::Text)?;
    if start.is_empty() {
        // The name can have a line of its own.
        let next = inside.next().map(std::slice::from_ref);
        start = next.map(printed_lines).unwrap_or_default().concat();
    }
    Some(Caption {
        kind,
        label,
        start,
        bounds: region.bounds,
    })
}

/// The next caption above or below in the same column, as far as it stands on that side.
fn owner(body: &Region, captions: &[Caption], side: impl Fn(FloatKind) -> Side) -> Option<usize> {
    let middle = body.bounds.center().y;
    let in_column = |caption: &Caption| {
        let (a, b) = (&caption.bounds, &body.bounds);
        a.x < b.x + b.w && b.x < a.x + a.w
    };
    let next = |wanted: Side| {
        let gap = |caption: &Caption| match wanted {
            Side::Above => middle - caption.bounds.center().y,
            Side::Below => caption.bounds.center().y - middle,
        };
        let beside = captions.iter().enumerate();
        beside
            .filter(|(_, caption)| in_column(caption) && gap(caption) > 0.0)
            .min_by(|(_, a), (_, b)| gap(a).total_cmp(&gap(b)))
            .filter(|(_, caption)| side(caption.kind) == wanted)
    };
    let fits =
        |caption: &Caption| (caption.kind == FloatKind::Table) == (body.kind == RegionKind::Table);
    match (next(Side::Above), next(Side::Below)) {
        (Some(above), Some(below)) => match (fits(above.1), fits(below.1)) {
            (true, false) => Some(above.0),
            (false, true) => Some(below.0),
            _ => None,
        },
        (one, other) => one.or(other).map(|(at, _)| at),
    }
}
