//! Titles of sections that the PDF stores with labels of LaTeX in the place of what they print.

use super::structure::Place;
use crate::pdf::text::{printed_glyphs, TextLine};

/// How many printed lines a title can run over.
const LINES: usize = 4;

pub(super) fn has_label(title: &str) -> bool {
    around_labels(title).is_some()
}

/// The title as it is printed at its place on a page of these lines, when it holds labels and all
/// else of it is printed there in the same order. Otherwise as it is.
pub(super) fn printed(lines: &[TextLine], title: String, place: Place) -> String {
    let Some(parts) = around_labels(&title) else {
        return title;
    };
    let printed = printed_glyphs(lines);
    let texts: Vec<String> = printed
        .iter()
        .map(|glyphs| glyphs.iter().map(|glyph| glyph.text).collect())
        .collect();
    let bottom = |i: usize| {
        let ends = printed[i].iter().map(|g| g.bounds.y + g.bounds.h);
        ends.fold(f64::MIN, f64::max)
    };
    let found = (0..texts.len())
        .filter(|i| bottom(*i) > place.y)
        .filter_map(|i| {
            let below = &texts[i..texts.len().min(i + LINES)];
            Some((bottom(i), filled(&parts, below)?))
        })
        .min_by(|(a, _), (b, _)| a.total_cmp(b))
        .map(|(_, found)| found);
    found.unwrap_or(title)
}

/// What stands before, between and after the labels. None without a label, such as `thm:main`.
fn around_labels(title: &str) -> Option<Vec<String>> {
    let is_in_label = |c: char| c.is_ascii_alphanumeric() || ":_-.".contains(c);
    let mut parts = vec![String::new()];
    for word in title.split_whitespace() {
        let start = word.find(is_in_label).unwrap_or(word.len());
        let label = word[start..].trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
        let is_label = label.chars().all(is_in_label)
            && label.split_once(':').is_some_and(|(kind, name)| {
                !kind.is_empty() && kind.chars().all(|c| c.is_ascii_lowercase()) && !name.is_empty()
            });
        let open = parts.last_mut()?;
        if !open.is_empty() {
            open.push(' ');
        }
        if is_label {
            open.push_str(&word[..start]);
            parts.push(word[start + label.len()..].to_owned());
        } else {
            open.push_str(word);
        }
    }
    (parts.len() > 1).then_some(parts)
}

/// The parts with what is printed between them. The first one starts in the first line, and what
/// stands at the end of a title goes to the end of its line.
fn filled(parts: &[String], lines: &[String]) -> Option<String> {
    let (first, rest) = parts.split_first()?;
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let text = words(&lines.join(" "));
    // Many styles print a title in small capitals, which the text has as capitals.
    let plain = text.to_ascii_lowercase();
    let at = plain.find(&first.trim().to_ascii_lowercase())?;
    let is_in_capitals = first.contains(|c: char| c.is_ascii_lowercase())
        && !text[at..at + first.trim().len()].contains(|c: char| c.is_ascii_lowercase());
    if first.trim().is_empty() || at >= words(&lines[0]).len() {
        return None;
    }
    let mut out = first.clone();
    let mut from = at + first.trim_end().len();
    for (i, part) in rest.iter().enumerate() {
        let end = match part.trim() {
            "" if i + 1 == rest.len() => {
                let mut ends = Vec::new();
                let mut length = 0;
                for line in lines {
                    length += words(line).len();
                    ends.push(length);
                    length += 1;
                }
                *ends.iter().find(|end| **end > from + 1)? - from
            }
            "" => return None,
            next => plain[from..].find(&next.to_ascii_lowercase())?,
        };
        let label = text[from..from + end].trim();
        match is_in_capitals {
            true => out.push_str(&capitalized(label)),
            false => out.push_str(label),
        }
        out.push_str(part);
        from += end + part.trim().len();
    }
    Some(out)
}

fn capitalized(text: &str) -> String {
    let word = |word: &str| {
        let (first, rest) = word.split_at(word.chars().next().map_or(0, char::len_utf8));
        first.to_owned() + &rest.to_lowercase()
    };
    text.split(' ').map(word).collect::<Vec<_>>().join(" ")
}
