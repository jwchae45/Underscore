//! The figures and tables of a document, by their printed captions.

use super::structure::Place;
use super::{Float, FloatKind, LinkTarget};
use crate::error::CoreError;
use crate::pdf::text::{printed_lines, TextLine, TextPages};
use std::collections::{BTreeMap, HashMap};

/// hyperref names the place of a figure `figure.<number>` or `figure.caption.<number>`.
fn kind_of(name: &[u8]) -> Option<FloatKind> {
    match name.split(|c| *c == b'.').next()? {
        b"figure" => Some(FloatKind::Figure),
        b"table" => Some(FloatKind::Table),
        _ => None,
    }
}

struct Caption {
    kind: FloatKind,
    number: String,
    label: String,
    start: String,
    /// Whether a mark ends the number. Without one it can be a sentence too.
    is_closed: bool,
}

/// What a line says that begins as a caption does, as in "Figure 3: The loss" or "Table A.1. Data".
fn caption(line: &str) -> Option<Caption> {
    let (word, rest) = line.trim().split_once(char::is_whitespace)?;
    let kind = match word.to_ascii_lowercase().as_str() {
        "figure" | "fig." | "fig" => FloatKind::Figure,
        "table" => FloatKind::Table,
        _ => return None,
    };
    let rest = rest.trim_start();
    let end = rest.find(|c: char| c.is_whitespace() || c == ':' || c == '|');
    let (number, after) = rest.split_at(end.unwrap_or(rest.len()));
    let after = after.trim_start();
    let is_closed = number.ends_with('.') || after.starts_with([':', '|']);
    let number = number.trim_end_matches('.');
    let is_number = number.contains(|c: char| c.is_ascii_digit())
        && number
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c));
    is_number.then(|| Caption {
        kind,
        number: number.to_ascii_lowercase(),
        label: format!("{word} {number}"),
        start: after.trim_start_matches([':', '|']).trim().to_owned(),
        is_closed,
    })
}

/// The figure or table that the first line of a caption names, its name as it is printed, and the
/// rest of the line. With `is_text`, only a line that no sentence begins with.
pub(crate) fn caption_on(line: &TextLine, is_text: bool) -> Option<(FloatKind, String, String)> {
    let text = printed_lines(std::slice::from_ref(line));
    let caption = caption(text.first()?).filter(|caption| caption.is_closed || !is_text)?;
    Some((caption.kind, caption.label, caption.start))
}

/// The figures and tables whose place the document stores, in its order. A sentence can begin a
/// line as a caption does, so of the lines with one number the one that is nearest below a place
/// counts. One without a mark after its number has to be the first below a place.
pub(super) fn read(
    document: &TextPages<'_>,
    places: &BTreeMap<Vec<u8>, Place>,
) -> Result<Vec<Float>, CoreError> {
    let mut by_page: BTreeMap<i32, Vec<(FloatKind, f64)>> = BTreeMap::new();
    for (name, place) in places {
        if let Some(kind) = kind_of(name) {
            by_page.entry(place.page).or_default().push((kind, place.y));
        }
    }
    let mut nearest: HashMap<(FloatKind, String), (f64, usize, Float)> = HashMap::new();
    for (page, places) in by_page {
        let lines = document.lines(page)?.iter().enumerate();
        let captions: Vec<(usize, &TextLine, Caption)> = lines
            .filter_map(|(order, line)| {
                let text = printed_lines(std::slice::from_ref(line));
                Some((order, line, caption(text.first()?)?))
            })
            .collect();
        let bottom_of = |line: &TextLine| line.bounds.y + line.bounds.h;
        let is_first_below = |own: &TextLine, kind: FloatKind, y: f64| {
            let mut same = captions.iter().filter(|(.., other)| other.kind == kind);
            !same.any(|(_, line, _)| y < bottom_of(line) && bottom_of(line) < bottom_of(own))
        };
        for (order, line, caption) in &captions {
            let bottom = bottom_of(line);
            let above = places
                .iter()
                .filter(|(kind, y)| *kind == caption.kind && *y < bottom)
                .map(|(_, y)| *y)
                .max_by(f64::total_cmp);
            let Some(y) = above else { continue };
            if !caption.is_closed && !is_first_below(line, caption.kind, y) {
                continue;
            }
            let key = (caption.kind, caption.number.clone());
            if nearest.get(&key).is_none_or(|(gap, ..)| bottom - y < *gap) {
                let float = Float {
                    kind: caption.kind,
                    label: caption.label.clone(),
                    start: caption.start.clone(),
                    target: LinkTarget { page, y },
                };
                nearest.insert(key, (bottom - y, *order, float));
            }
        }
    }
    let mut found: Vec<_> = nearest.into_values().collect();
    found.sort_by_key(|(_, order, float)| (float.target.page, *order));
    Ok(found.into_iter().map(|(.., float)| float).collect())
}
