//! The text of each bibliography entry: the lines from the one its named place introduces up to
//! the line before the next entry's.

use super::list::{self, At, List};
use super::structure::{is_citation, CitationLink, Place, PlaceLink, Structure};
use crate::error::CoreError;
use crate::geometry::{same_text_line, Bounds};
use crate::pdf::text::{Glyph, TextLine, TextPages};
use std::collections::{BTreeMap, HashSet};
use unicode_normalization::UnicodeNormalization;

pub(crate) struct Entry {
    pub target: Vec<u8>,
    pub text: String,
    /// The text without the hyphens that only a line break put into words.
    pub mended: String,
    pub lines: Vec<(i32, Bounds)>,
}

/// Two heights this close are the same one; the coordinates in the file are rounded.
pub(super) const HEIGHT_SLACK_PT: f64 = 0.5;

pub(super) fn text_of(line: &TextLine) -> String {
    line.glyphs.iter().map(|g| g.text).collect()
}

/// Letters of one word touch, words stand a fifth of the line height apart or more. PDFium also
/// puts a space where the drawing jumps to an accent and back.
const SPACE_SHARE: f64 = 0.05;

/// The accent that TeX prints as a glyph of its own, as a mark on a letter.
fn accent(glyph: &Glyph) -> Option<char> {
    Some(match glyph.text {
        '`' => '\u{300}',
        '\u{B4}' => '\u{301}',
        '\u{2C6}' => '\u{302}',
        '\u{2DC}' => '\u{303}',
        '\u{AF}' => '\u{304}',
        '\u{2D8}' => '\u{306}',
        '\u{2D9}' => '\u{307}',
        '\u{A8}' => '\u{308}',
        '\u{2DA}' => '\u{30A}',
        '\u{2DD}' => '\u{30B}',
        '\u{2C7}' => '\u{30C}',
        '\u{B8}' => '\u{327}',
        '\u{2DB}' => '\u{328}',
        _ => return None,
    })
}

/// A letter with the accents that are printed on it.
struct Letter {
    text: String,
    bounds: Bounds,
}

impl From<&Glyph> for Letter {
    fn from(glyph: &Glyph) -> Letter {
        Letter {
            text: glyph.text.to_string(),
            bounds: glyph.bounds,
        }
    }
}

/// The lines of an entry as they are printed. An accent, which the document may draw long after
/// its letter, goes on the letter its box lies in, and the pieces it broke the line into are put
/// together again.
fn printed(own: &[(i32, &TextLine)]) -> Vec<String> {
    let mut lines: Vec<(i32, Vec<Letter>)> = Vec::with_capacity(own.len());
    let mut marks = Vec::new();
    for (page, line) in own {
        let mut ends = None;
        let mut letters = Vec::with_capacity(line.glyphs.len());
        for glyph in &line.glyphs {
            if let Some(mark) = accent(glyph) {
                marks.push((*page, mark, glyph));
                ends = Some(glyph.bounds.x + glyph.bounds.w);
                continue;
            }
            // PDFium puts a space where the drawing goes back from the accent.
            let is_after = ends
                .take()
                .is_some_and(|x| (glyph.bounds.x - x).abs() < 0.1);
            if !(is_after && glyph.text == ' ') {
                letters.push(Letter::from(glyph));
            }
        }
        lines.push((*page, letters));
    }
    let has_marks = !marks.is_empty();
    for (page, mark, own) in marks {
        let center = own.bounds.center();
        let letter = lines
            .iter_mut()
            .filter(|(other, _)| *other == page)
            .flat_map(|(_, letters)| letters)
            .filter(|g| g.text.contains(char::is_alphabetic) && g.bounds.contains(center))
            .min_by(|a, b| {
                let away = |g: &Letter| (g.bounds.center().x - center.x).abs();
                away(a).total_cmp(&away(b))
            });
        match letter {
            Some(letter) => {
                let base = letter.text.replace('\u{131}', "i").replace('\u{237}', "j");
                letter.text = base.chars().chain([mark]).nfc().collect();
            }
            None => lines.push((page, vec![Letter::from(own)])),
        }
    }
    let mut out: Vec<Vec<Letter>> = Vec::new();
    let mut open_page = None;
    for (page, line) in lines {
        let is_drawn = |letter: &&Letter| letter.text != " ";
        let Some(first) = line.iter().find(is_drawn) else {
            continue;
        };
        let last = out.last().and_then(|open| open.iter().rfind(is_drawn));
        let goes_on = last.is_some_and(|last| {
            let gap = first.bounds.x - last.bounds.x - last.bounds.w;
            open_page == Some(page)
                && same_text_line(&last.bounds, &first.bounds)
                && gap.abs() < first.bounds.h
        });
        match out.last_mut().filter(|_| goes_on) {
            Some(open) => open.extend(line),
            None => out.push(line),
        }
        open_page = Some(page);
    }
    out.iter()
        .map(|glyphs| {
            let is_kept = |i: usize| {
                let around = glyphs[..i].last().zip(glyphs.get(i + 1));
                !has_marks
                    || glyphs[i].text != " "
                    || around.is_none_or(|(a, b)| {
                        b.bounds.x - a.bounds.x - a.bounds.w > SPACE_SHARE * a.bounds.h
                    })
            };
            let kept = (0..glyphs.len()).filter(|i| is_kept(*i));
            kept.map(|i| glyphs[i].text.as_str()).collect()
        })
        .collect()
}

/// The words of a document as they stand inside its lines, those with a hyphen as well.
pub(crate) struct Words(HashSet<String>);

impl Words {
    fn of(document: &TextPages<'_>) -> Result<Words, CoreError> {
        let mut words = Words(HashSet::new());
        for page in 1..=document.page_count() {
            for line in document.lines(page)?.iter() {
                words.add(&text_of(line));
            }
        }
        Ok(words)
    }

    pub(crate) fn of_lines<'a>(lines: impl Iterator<Item = &'a str>) -> Words {
        let mut words = Words(HashSet::new());
        lines.for_each(|line| words.add(line));
        words
    }

    fn add(&mut self, line: &str) {
        let text = line.to_lowercase();
        for word in text.split(|c: char| !c.is_alphabetic() && c != '-') {
            let mut before: Option<&str> = None;
            for part in word.split('-') {
                if let Some(before) = before {
                    self.0.insert(format!("{before}-{part}"));
                }
                // Most words are there already, and a paper has tens of thousands.
                if !self.0.contains(part) {
                    self.0.insert(part.to_owned());
                }
                before = Some(part);
            }
        }
    }

    /// Takes out a hyphen when the document has the word without it and never with it.
    fn mend(&self, text: &str) -> String {
        let broken = self.breaks(text);
        let kept = text.char_indices().filter(|(at, _)| !broken.contains(at));
        kept.map(|(_, c)| c).collect()
    }

    /// Where the hyphens stand that [`Self::mend`] takes out.
    pub(crate) fn breaks(&self, text: &str) -> Vec<usize> {
        let mut broken = Vec::new();
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('-') {
            out.push_str(before);
            let start = out.rfind(|c: char| !c.is_alphabetic());
            let start = start.map_or(0, |at| {
                at + out[at..].chars().next().map_or(0, char::len_utf8)
            });
            let end = after
                .find(|c: char| !c.is_alphabetic())
                .unwrap_or(after.len());
            let (first, second) = (out[start..].to_lowercase(), after[..end].to_lowercase());
            let is_broken = !first.is_empty()
                && !second.is_empty()
                && self.0.contains(&format!("{first}{second}"))
                && !self.0.contains(&format!("{first}-{second}"));
            if is_broken {
                broken.push(text.len() - after.len() - 1);
            } else {
                out.push('-');
            }
            rest = after;
        }
        broken
    }
}

/// Lines as running text. A word broken at a hyphen goes on without a space.
pub(crate) fn joined(lines: impl Iterator<Item = String>) -> String {
    let mut text = String::new();
    for line in lines {
        let line = line.trim();
        if !text.is_empty() && !line.is_empty() && !text.ends_with('-') {
            text.push(' ');
        }
        text.push_str(line);
    }
    text
}

/// The nearest line below a place. The place sits at or above the start of its line, up to a
/// paragraph indent to the left of it, which in two columns can fall on the end of a line of the
/// column before.
fn line_below(lines: &[&TextLine], place: &Place) -> Option<usize> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.bounds.h > 0.0)
        .filter_map(|(index, line)| {
            let b = line.bounds;
            let down = b.y + b.h / 2.0 - place.y;
            let x = place.x.unwrap_or(b.x);
            let is_at_its_start = x < b.x + b.w / 2.0;
            (down >= 0.0 && is_at_its_start).then_some((index, down + (b.x - x).max(0.0)))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index)
}

/// Left and right pages may carry heads of their own, so a head repeats within two pages.
const HEADS_REPEAT_WITHIN: i32 = 2;

/// The outermost lines of a page, as their height and their text without its numbers.
fn edges(lines: &[TextLine]) -> Vec<(f64, String)> {
    let heights = || {
        lines
            .iter()
            .filter(|l| l.bounds.h > 0.0)
            .map(|l| l.bounds.y)
    };
    let (Some(top), Some(bottom)) = (heights().reduce(f64::min), heights().reduce(f64::max)) else {
        return Vec::new();
    };
    lines
        .iter()
        .filter(|line| {
            [top, bottom]
                .iter()
                .any(|edge| (line.bounds.y - edge).abs() <= HEIGHT_SLACK_PT)
        })
        .map(|line| (line.bounds.y, unnumbered(line)))
        .collect()
}

fn unnumbered(line: &TextLine) -> String {
    let text = text_of(line);
    text.trim().replace(|c: char| c.is_ascii_digit(), "")
}

/// The lines of some pages, by their number.
pub(super) type Body<'d> = BTreeMap<i32, Vec<&'d TextLine>>;

/// The lines of each page without its running heads and page number: outermost lines that a page
/// nearby has at the same height, whatever number they carry.
pub(super) fn body_lines<'d>(
    document: &TextPages<'d>,
    pages: std::ops::RangeInclusive<i32>,
) -> Result<Body<'d>, CoreError> {
    let around = (pages.start() - HEADS_REPEAT_WITHIN).max(1)
        ..=(pages.end() + HEADS_REPEAT_WITHIN).min(document.page_count());
    let edges: BTreeMap<i32, Vec<(f64, String)>> = around
        .map(|page| Ok((page, edges(document.lines(page)?))))
        .collect::<Result<_, CoreError>>()?;
    let mut lines: Body<'d> = pages
        .map(|page| Ok((page, document.lines(page)?.iter().collect())))
        .collect::<Result<_, CoreError>>()?;
    for (page, lines) in &mut lines {
        let nearby = page - HEADS_REPEAT_WITHIN..=page + HEADS_REPEAT_WITHIN;
        lines.retain(|line| {
            let text = unnumbered(line);
            let is_in = |edges: &[(f64, String)]| {
                edges.iter().any(|(y, other)| {
                    (line.bounds.y - y).abs() <= HEIGHT_SLACK_PT && *other == text
                })
            };
            let repeats = edges
                .range(nearby.clone())
                .any(|(other, edges)| other != page && is_in(edges));
            !(repeats && is_in(&edges[page]))
        });
    }
    Ok(lines)
}

/// How far a line starts below a height.
fn drop_to(line: &TextLine, y: f64) -> f64 {
    line.glyphs.first().map_or(line.bounds.y, |g| g.bounds.y) - y
}

/// LaTeX raises a named place one line height above the baseline of its line, which leaves it
/// less than a line above the text.
fn is_just_below(line: &TextLine, y: f64) -> bool {
    line.bounds.h > 0.0 && (-HEIGHT_SLACK_PT..line.bounds.h).contains(&drop_to(line, y))
}

/// The drop most places without a sideways position agree on. It is the same for all entries of
/// a bibliography, which tells their lines from lines of the other column.
fn usual_drop(structure: &Structure, pages: &Body<'_>) -> Option<f64> {
    let drops: Vec<Vec<f64>> = structure
        .places
        .iter()
        .filter(|(name, place)| is_citation(name) && place.x.is_none())
        .filter_map(|(_, place)| Some((place, pages.get(&place.page)?)))
        .map(|(place, lines)| {
            lines
                .iter()
                .filter(|line| is_just_below(line, place.y))
                .map(|line| drop_to(line, place.y))
                .collect()
        })
        .collect();
    let agreeing = |drop: f64| {
        drops
            .iter()
            .filter(|own| own.iter().any(|d| (d - drop).abs() <= HEIGHT_SLACK_PT))
            .count()
    };
    drops
        .iter()
        .flatten()
        .copied()
        .max_by_key(|drop| agreeing(*drop))
}

/// The words a reader clicks on to reach an entry: an author and a year, or its number.
fn link_words(
    document: &TextPages<'_>,
    citations: &[CitationLink],
    target: &[u8],
) -> Result<HashSet<String>, CoreError> {
    let mut words = HashSet::new();
    for link in citations.iter().filter(|link| link.target == target) {
        for line in document.lines(link.page)?.iter() {
            let text: String = line
                .glyphs
                .iter()
                .filter(|glyph| link.bounds.contains(glyph.bounds.center()))
                .map(|glyph| glyph.text)
                .collect();
            words.extend(words_of(&text));
        }
    }
    Ok(words)
}

/// The line of a place that has no sideways position. Where both columns have a line at its
/// height, the meant one shares the words of the links to it.
fn line_at_height(
    document: &TextPages<'_>,
    citations: &[CitationLink],
    lines: &[&TextLine],
    usual_drop: f64,
    (target, place): (&[u8], &Place),
) -> Result<Option<usize>, CoreError> {
    let at_its_height: Vec<usize> = (0..lines.len())
        .filter(|i| lines[*i].bounds.h > 0.0)
        .filter(|i| (drop_to(lines[*i], place.y) - usual_drop).abs() <= HEIGHT_SLACK_PT)
        .collect();
    if at_its_height.len() < 2 {
        return Ok(at_its_height.first().copied());
    }
    let words = link_words(document, citations, target)?;
    Ok(at_its_height.into_iter().rev().max_by_key(|i| {
        let entry: HashSet<String> = lines[*i..]
            .iter()
            .take(2)
            .flat_map(|line| words_of(&text_of(line)))
            .collect();
        words.intersection(&entry).count()
    }))
}

/// Lowercase words long enough to tell entries apart, and numbers.
fn words_of(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() > 2 || word.parse::<u32>().is_ok())
        .map(str::to_lowercase)
        .collect()
}

/// Entries in reading order. Lines come in the order the document draws them, which is what
/// carries an entry across a column or a page.
pub(crate) fn read(
    document: &TextPages<'_>,
    structure: &Structure,
) -> Result<Vec<Entry>, CoreError> {
    let cited: Vec<(&Vec<u8>, &Place)> = structure
        .places
        .iter()
        .filter(|(name, _)| is_citation(name))
        .collect();
    let (Some(first), Some(last)) = (
        cited.iter().map(|(_, place)| place.page).min(),
        cited.iter().map(|(_, place)| place.page).max(),
    ) else {
        return Ok(Vec::new());
    };
    let pages = body_lines(document, first..=last)?;
    let usual_drop = usual_drop(structure, &pages);

    let mut starts: Vec<((i32, usize), &Vec<u8>)> = Vec::new();
    for (name, place) in cited {
        let lines = &pages[&place.page];
        let line = match (place.x, usual_drop) {
            (None, Some(drop)) => {
                line_at_height(document, &structure.citations, lines, drop, (name, place))?
            }
            _ => None,
        };
        if let Some(line) = line.or_else(|| line_below(lines, place)) {
            starts.push(((place.page, line), name));
        }
    }
    starts.sort();
    // The last entry stops at the next thing the document names on its page.
    let after = starts.last().map_or(0, |((_, line), _)| line + 1);
    let end = structure
        .places
        .iter()
        .filter(|(name, place)| place.page == last && !is_citation(name))
        .filter_map(|(_, place)| {
            let lines = &pages[&last];
            match place.x {
                Some(_) => line_below(lines, place).filter(|line| *line >= after),
                None => (after..lines.len()).find(|i| is_just_below(lines[*i], place.y)),
            }
        })
        .min()
        .map_or((last + 1, 0), |line| (last, line));

    let starts = starts.into_iter().map(|(at, name)| (at, name.clone()));
    cut(document, &pages, &starts.collect::<Vec<_>>(), end)
}

/// The entries of a list that is found by how it looks, each with its number as the target, and
/// the links that lead to where one of them starts.
pub(super) fn read_unnamed(
    document: &TextPages<'_>,
    lists: &[List<'_>],
    links: &[PlaceLink],
) -> Result<(Vec<Entry>, Vec<CitationLink>), CoreError> {
    let Some(list) = list::longest(lists) else {
        return Ok(Default::default());
    };
    let starts: Vec<(At, Vec<u8>)> = list
        .starts
        .iter()
        .enumerate()
        .map(|(ordinal, at)| (*at, ordinal.to_string().into_bytes()))
        .collect();
    let entries = cut(document, &list.pages, &starts, list.end)?;
    // An entry can link back to the pages that cite it.
    let is_in_list = |link: &PlaceLink| {
        let mut lines = entries.iter().flat_map(|entry| &entry.lines);
        lines.any(|(page, line)| *page == link.page && line.contains(link.bounds.center()))
    };
    let citations = links
        .iter()
        .filter(|link| !is_in_list(link))
        .filter_map(|link| {
            let lines = list.pages.get(&link.place.page)?;
            let target = start_at(lines, &starts, &link.place)?;
            Some(CitationLink {
                target: target.to_vec(),
                page: link.page,
                bounds: link.bounds,
            })
        })
        .collect();
    Ok((entries, citations))
}

/// The entry that starts at a place. A place without a sideways position has none when an entry
/// of another column starts at its height too.
fn start_at<'a>(
    lines: &[&TextLine],
    starts: &'a [(At, Vec<u8>)],
    place: &Place,
) -> Option<&'a [u8]> {
    let nearest = place.x.and_then(|_| line_below(lines, place));
    let mut own = starts.iter().filter(|((page, line), _)| {
        *page == place.page
            && is_just_below(lines[*line], place.y)
            && (place.x.is_none() || nearest == Some(*line))
    });
    let (_, target) = own.next()?;
    own.next().is_none().then_some(target)
}

/// The text from each start to the next.
fn cut(
    document: &TextPages<'_>,
    pages: &Body<'_>,
    starts: &[(At, Vec<u8>)],
    end: At,
) -> Result<Vec<Entry>, CoreError> {
    let words = Words::of(document)?;
    Ok(starts
        .iter()
        .enumerate()
        .map(|(i, (from, target))| {
            let to = starts[i + 1..]
                .iter()
                .map(|(at, _)| *at)
                .find(|at| at > from)
                .unwrap_or(end);
            let own: Vec<(i32, &TextLine)> = pages
                .range(from.0..=to.0)
                .flat_map(|(page, lines)| {
                    lines
                        .iter()
                        .enumerate()
                        .map(|(i, line)| ((*page, i), *line))
                })
                .filter(|(at, _)| from <= at && *at < to)
                .map(|((page, _), line)| (page, line))
                .collect();
            let text = joined(printed(&own).into_iter());
            Entry {
                target: target.clone(),
                mended: words.mend(&text),
                text,
                lines: own
                    .iter()
                    .map(|(page, line)| (*page, line.bounds))
                    .collect(),
            }
        })
        .collect())
}
