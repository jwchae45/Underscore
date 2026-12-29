//! The text of each bibliography entry: the lines from the one its named place introduces up to
//! the line before the next entry's.

use super::list::{self, At, List};
use super::structure::{entry_number, is_citation, CitationLink, Place, PlaceLink, Structure};
use super::style;
use crate::error::CoreError;
use crate::geometry::{same_text_line, Bounds};
use crate::pdf::text::{Glyph, TextLine, TextPages};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;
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

/// What is printed at each link, given as where it leads, its page and its box. A citation that
/// goes on in the next line has a link for each part, which can break a word, so links in a row to
/// the same place have the text of all of them.
fn printed_at<T: PartialEq>(
    document: &TextPages<'_>,
    links: &[(T, i32, Bounds)],
) -> Result<Vec<String>, CoreError> {
    let mut out = Vec::new();
    for run in links.chunk_by(|a, b| a.0 == b.0) {
        let mut text = String::new();
        for (_, page, bounds) in run {
            let broken = text.trim_end().strip_suffix('-').map(str::len);
            if let Some(end) = broken {
                text.truncate(end);
            }
            text.push_str(&printed_under(document, *page, bounds)?);
        }
        out.extend(run.iter().map(|_| text.clone()));
    }
    Ok(out)
}

/// The text of a page inside of a box, a space after each line.
fn printed_under(
    document: &TextPages<'_>,
    page: i32,
    bounds: &Bounds,
) -> Result<String, CoreError> {
    let mut text = String::new();
    for line in document.lines(page)?.iter() {
        let own = line.glyphs.iter();
        let own = own.filter(|glyph| bounds.contains(glyph.bounds.center()));
        text.extend(own.map(|glyph| glyph.text));
        text.push(' ');
    }
    Ok(text)
}

/// The words a reader clicks on to reach an entry: an author and a year, or its number.
fn link_words(
    document: &TextPages<'_>,
    citations: &[CitationLink],
    target: &[u8],
) -> Result<HashSet<String>, CoreError> {
    let mut words = HashSet::new();
    for link in citations.iter().filter(|link| link.target == target) {
        words.extend(words_of(&printed_under(document, link.page, &link.bounds)?));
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

/// Where the entries start and the last one ends, on the pages they are on.
struct Starts<'d> {
    pages: Rc<Body<'d>>,
    starts: Vec<(At, Vec<u8>)>,
    end: At,
}

/// Entries in reading order, and the links that lead to them. Lines come in the order the document
/// draws them, which is what carries an entry across a column or a page.
pub(super) fn read(
    document: &TextPages<'_>,
    lists: &[List<'_>],
    structure: &Structure,
) -> Result<(Vec<Entry>, Vec<CitationLink>), CoreError> {
    let named = named(document, structure)?;
    let numbers = numbers_named(structure);
    let by_number = match numbers.iter().zip(1..).all(|(number, own)| *number == own) {
        true => list::numbered(document, first_named(structure), numbers.len())?,
        false => None,
    };
    let list = list::longest(lists).or(by_number.as_ref());
    let targets = match list {
        Some(list) => targets_in(document, list, structure, named.as_ref())?,
        None => None,
    };
    let entries_in = |found: &Starts<'_>| cut(document, &found.pages, &found.starts, found.end);
    let named = match named {
        Some(named) if targets.is_none() => Some((entries_in(&named)?, named)),
        _ => None,
    };
    let is_named = named.as_ref().is_some_and(|(entries, _)| {
        let texts = entries.iter().map(|entry| entry.mended.as_str());
        list.is_none() || numbers.is_empty() || style::style_of(texts).is_some()
    });
    let mut links = structure.place_links.clone();
    let (entries, found, targets) = match (named, list) {
        (Some((entries, found)), _) if is_named => (entries, found, HashMap::new()),
        (_, Some(list)) => {
            let ordinals = (0..list.starts.len()).map(target_of);
            let found = Starts {
                pages: list.pages.clone(),
                starts: list.starts.iter().copied().zip(ordinals).collect(),
                end: list.end,
            };
            if targets.is_none() {
                // The names fit neither by place nor by number, and say no more than a place.
                links.extend(structure.citations.iter().filter_map(|link| {
                    Some(PlaceLink {
                        page: link.page,
                        bounds: link.bounds,
                        place: *structure.places.get(&link.target)?,
                    })
                }));
            }
            (entries_in(&found)?, found, targets.unwrap_or_default())
        }
        _ => return Ok(Default::default()),
    };
    let own = structure.citations.iter().map(|link| CitationLink {
        target: targets.get(&link.target).unwrap_or(&link.target).clone(),
        ..link.clone()
    });
    let mut citations: Vec<CitationLink> = own.collect();
    if is_named {
        let at = citations.iter().map(|c| (&c.target, c.page, c.bounds));
        let printed = printed_at(document, &at.collect::<Vec<_>>())?;
        let mut printed = printed.iter();
        citations.retain(|link| {
            // A publisher does not always name an entry where it is printed.
            let entry = entries.iter().find(|entry| entry.target == link.target);
            let entry = entry.filter(|_| entry_number(&link.target).is_some());
            let printed = printed.next();
            entry
                .zip(printed)
                .is_none_or(|(entry, printed)| stands_for(printed, entry))
        });
    }
    citations.extend(unnamed_links(document, &found, &entries, &links)?);
    Ok((entries, citations))
}

/// The numbers that a publisher names entries by, in order.
fn numbers_named(structure: &Structure) -> BTreeSet<usize> {
    let names = structure.places.keys();
    names.filter_map(|name| entry_number(name)).collect()
}

/// The first page that has a named entry.
fn first_named(structure: &Structure) -> i32 {
    let own = structure
        .places
        .iter()
        .filter(|(name, _)| is_citation(name));
    own.map(|(_, place)| place.page).min().unwrap_or(1)
}

fn target_of(ordinal: usize) -> Vec<u8> {
    ordinal.to_string().into_bytes()
}

/// From the name of a place to the target of the entry that it is.
type Targets = HashMap<Vec<u8>, Vec<u8>>;

/// Which entry of a list that is found by how it looks each named place is. None when the names do
/// not fit the list, or tell as much as the list does.
fn targets_in(
    document: &TextPages<'_>,
    list: &List<'_>,
    structure: &Structure,
    named: Option<&Starts<'_>>,
) -> Result<Option<Targets>, CoreError> {
    let Some(named) = named else {
        return Ok(Some(HashMap::new()));
    };
    let line_at = |pages: &Body<'_>, (page, line): At| (page, pages[&page][line].bounds);
    let own = list.starts.iter().map(|at| line_at(&list.pages, *at));
    let listed: Vec<(i32, Bounds)> = own.collect();
    let by_place = named.starts.iter().map(|(at, name)| {
        let line = line_at(&named.pages, *at);
        Some((name, listed.iter().position(|other| *other == line)?))
    });
    if let Some(by_place) = by_place.collect::<Option<Vec<_>>>() {
        // A document can name only the entries that it cites.
        let entries: HashSet<usize> = by_place.iter().map(|(_, ordinal)| *ordinal).collect();
        if entries.len() == by_place.len() {
            let targets = by_place.into_iter();
            let targets = targets.map(|(name, ordinal)| (name.clone(), target_of(ordinal)));
            return Ok((listed.len() > entries.len()).then(|| targets.collect()));
        }
    }
    // A publisher names an entry by its number and not always where it is printed.
    if !list.is_labelled() {
        return Ok(None);
    }
    let mut targets = HashMap::new();
    for name in structure.places.keys().filter(|name| is_citation(name)) {
        let number = match entry_number(name) {
            Some(number) => Some(number),
            None => match printed_number(document, &structure.citations, name)? {
                Printed::One(number) => Some(number),
                Printed::Unclear => None,
                Printed::Several => return Ok(None),
            },
        };
        if let Some(number) = number {
            if !(1..=list.starts.len()).contains(&number) {
                return Ok(None);
            }
            targets.insert(name.clone(), target_of(number - 1));
        }
    }
    Ok(Some(targets))
}

enum Printed {
    One(usize),
    /// Different ones, so the citations are not by number.
    Several,
    Unclear,
}

/// The number that is printed where links to an entry are.
fn printed_number(
    document: &TextPages<'_>,
    citations: &[CitationLink],
    target: &[u8],
) -> Result<Printed, CoreError> {
    let mut found = Printed::Unclear;
    for link in citations.iter().filter(|link| link.target == target) {
        let numbers = numbers_of(&printed_under(document, link.page, &link.bounds)?);
        // More than one is a range.
        if let [number] = numbers[..] {
            match found {
                Printed::One(other) if other != number => return Ok(Printed::Several),
                _ => found = Printed::One(number),
            }
        }
    }
    Ok(found)
}

fn numbers_of(text: &str) -> Vec<usize> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter_map(|digits| digits.parse().ok())
        .collect()
}

/// Whether what is printed at a link can stand for an entry: its number, or a word of it.
fn stands_for(printed: &str, entry: &Entry) -> bool {
    if let Some(label) = list::label(&entry.text) {
        let numbers = numbers_of(printed);
        let label = label as usize;
        return match (numbers.iter().min(), numbers.iter().max()) {
            (Some(first), Some(last)) => (*first..=*last).contains(&label),
            _ => false,
        };
    }
    let words = words_of(printed);
    let own: HashSet<String> = words_of(&entry.text).into_iter().collect();
    words.is_empty() || words.iter().any(|word| own.contains(word))
}

fn named<'d>(
    document: &TextPages<'d>,
    structure: &Structure,
) -> Result<Option<Starts<'d>>, CoreError> {
    let cited: Vec<(&Vec<u8>, &Place)> = structure
        .places
        .iter()
        .filter(|(name, _)| is_citation(name))
        .collect();
    let (Some(first), Some(last)) = (
        cited.iter().map(|(_, place)| place.page).min(),
        cited.iter().map(|(_, place)| place.page).max(),
    ) else {
        return Ok(None);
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
    Ok(Some(Starts {
        starts: starts.collect(),
        pages: Rc::new(pages),
        end,
    }))
}

/// The links without a name of an entry that lead to where one starts.
fn unnamed_links(
    document: &TextPages<'_>,
    found: &Starts<'_>,
    entries: &[Entry],
    links: &[PlaceLink],
) -> Result<Vec<CitationLink>, CoreError> {
    // An entry can link back to the pages that cite it.
    let is_in_list = |link: &PlaceLink| {
        let mut lines = entries.iter().flat_map(|entry| &entry.lines);
        lines.any(|(page, line)| *page == link.page && line.contains(link.bounds.center()))
    };
    let links: Vec<&PlaceLink> = links.iter().filter(|link| !is_in_list(link)).collect();
    let at = links
        .iter()
        .map(|link| (link.place, link.page, link.bounds));
    let printed = printed_at(document, &at.collect::<Vec<_>>())?;
    let mut out = Vec::new();
    for (link, printed) in links.into_iter().zip(&printed) {
        let Some(lines) = found.pages.get(&link.place.page) else {
            continue;
        };
        let at_its_height: Vec<(usize, &Entry)> = found
            .starts
            .iter()
            .zip(entries)
            .filter(|(((page, line), _), _)| {
                *page == link.place.page && is_just_below(lines[*line], link.place.y)
            })
            .map(|(((_, line), _), entry)| (*line, entry))
            .collect();
        if at_its_height.is_empty() {
            continue;
        }
        let nearest = link.place.x.and_then(|_| line_below(lines, &link.place));
        let mut own = at_its_height
            .iter()
            .filter(|(line, _)| nearest.is_none_or(|nearest| nearest == *line))
            .filter(|(_, entry)| stands_for(printed, entry));
        // The other column can have one that fits at the same height.
        if let (Some((_, entry)), None) = (own.next(), own.next()) {
            out.push(CitationLink {
                target: entry.target.clone(),
                page: link.page,
                bounds: link.bounds,
            });
        }
    }
    Ok(out)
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
