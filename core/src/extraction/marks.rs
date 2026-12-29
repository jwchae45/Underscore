//! Citations that are printed but are not links: "[3, 5-7]" and "(Lovelace et al., 1843)".

use super::entries::Entry;
use super::list::{self, label};
use super::{is_range, ParsedEntry};
use crate::error::CoreError;
use crate::geometry::{union_bounds, Bounds};
use crate::openalex::resolver::{squashed, surname};
use crate::pdf::text::{TextLine, TextPages};
use std::collections::HashMap;

/// One entry that is cited at one place.
pub(super) struct Mark {
    pub ordinal: i32,
    pub page: i32,
    /// One for each line. Those of the whole range for the 4 of "[3-5]", which has no ink of its own.
    pub boxes: Vec<Bounds>,
}

/// What a citation says of an entry, and the entries that say the same.
struct Keys(HashMap<String, Vec<i32>>);

impl Keys {
    fn of(keys: impl Iterator<Item = (i32, Option<String>)>) -> Keys {
        let mut all: HashMap<String, Vec<i32>> = HashMap::new();
        for (ordinal, key) in keys {
            if let Some(key) = key {
                all.entry(key).or_default().push(ordinal);
            }
        }
        Keys(all)
    }

    /// Leaves out the numbers another list of the document gives to other works.
    fn without_others(mut self, own: &[Option<&ParsedEntry>], others: &[&list::List<'_>]) -> Keys {
        for (number, title) in others.iter().flat_map(|list| list.titles()) {
            let Some(number) = number.map(|number| number.to_string()) else {
                continue;
            };
            let is_same = |ordinal: i32| {
                let parsed = own.get(ordinal as usize).copied().flatten();
                let own = parsed.map(|parsed| squashed(&parsed.title));
                own.is_some() && own == title.as_deref().map(squashed)
            };
            if self.only(&number).is_some_and(|ordinal| !is_same(ordinal)) {
                self.0.remove(&number);
            }
        }
        self
    }

    fn only(&self, key: &str) -> Option<i32> {
        match self.0.get(key)?.as_slice() {
            [one] => Some(*one),
            _ => None,
        }
    }
}

/// A character of a page and the line and glyph it is.
type Placed = (char, usize, usize);

fn characters(lines: &[&TextLine]) -> Vec<Placed> {
    let mut out: Vec<Placed> = Vec::new();
    for (l, line) in lines.iter().enumerate() {
        for (g, glyph) in line.glyphs.iter().enumerate() {
            out.push((glyph.text, l, g));
        }
        let end = line.glyphs.len().saturating_sub(1);
        if !out.last().is_none_or(|(c, _, _)| c.is_whitespace()) {
            out.push((' ', l, end));
        }
    }
    out
}

fn boxes(lines: &[&TextLine], printed: &[Placed]) -> Vec<Bounds> {
    let mut own: Vec<(usize, Vec<Bounds>)> = Vec::new();
    for (c, line, glyph) in printed {
        let bounds = lines[*line].glyphs[*glyph].bounds;
        if c.is_whitespace() || bounds.w <= 0.0 {
            continue;
        }
        match own.last_mut() {
            Some((open, all)) if open == line => all.push(bounds),
            _ => own.push((*line, vec![bounds])),
        }
    }
    own.iter()
        .filter_map(|(_, all)| union_bounds(all))
        .collect()
}

/// A citation as the entry and the characters it is printed with.
type Found = (i32, std::ops::Range<usize>);

/// The numbers in each pair of brackets that holds numbers of entries and nothing else.
fn numbered(text: &[Placed], keys: &Keys) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    // The end of the brackets before when they hold one number, with that number.
    let mut before: Option<(usize, Number)> = None;
    for open in (0..text.len()).filter(|i| text[*i].0 == '[') {
        let inside = text[open + 1..]
            .iter()
            .take_while(|(c, _, _)| !"[]".contains(*c));
        let end = open + 1 + inside.count();
        if text.get(end).is_some_and(|(c, _, _)| *c == ']') {
            let found = numbers(text, open + 1..end, keys).unwrap_or_default();
            let only = number(text, open + 1..end).filter(|_| found.len() == 1);
            if let (Some((closed, low)), Some(high)) = (&before, &only) {
                let between: String = text[*closed..=open].iter().map(|(c, _, _)| *c).collect();
                if is_range(&between) {
                    out.extend(left_out(low, high, keys).unwrap_or_default());
                }
            }
            before = only.map(|number| (end, number));
            out.extend(found);
        }
    }
    out
}

/// A number and the characters it is printed with.
type Number = (u32, std::ops::Range<usize>);

fn number(text: &[Placed], range: std::ops::Range<usize>) -> Option<Number> {
    let printed: String = text[range.clone()].iter().map(|(c, _, _)| *c).collect();
    Some((printed.trim().parse().ok()?, range))
}

/// The numbers that a range leaves out, each with all of the range.
fn left_out(low: &Number, high: &Number, keys: &Keys) -> Option<Vec<Found>> {
    let span = low.1.start..high.1.end;
    let numbers = low.0 + 1..high.0;
    numbers
        .map(|number| Some((keys.only(&number.to_string())?, span.clone())))
        .collect()
}

fn numbers(text: &[Placed], inside: std::ops::Range<usize>, keys: &Keys) -> Option<Vec<Found>> {
    let mut out: Vec<Found> = Vec::new();
    let mut between = String::new();
    let mut at = inside.start;
    let mut low: Option<Number> = None;
    while at < inside.end {
        if !text[at].0.is_ascii_digit() {
            between.push(text[at].0);
            at += 1;
            continue;
        }
        let digits = text[at..inside.end]
            .iter()
            .take_while(|(c, _, _)| c.is_ascii_digit());
        let end = at + digits.count();
        let own = number(text, at..end)?;
        match (&low, between.trim()) {
            (None, "") | (Some(_), "," | ";") => {}
            (Some(low), dash) if is_range(dash) && low.0 < own.0 => {
                out.extend(left_out(low, &own, keys)?);
            }
            _ => return None,
        }
        out.push((keys.only(&own.0.to_string())?, at..end));
        low = Some(own);
        between.clear();
        at = end;
    }
    between.trim().is_empty().then_some(out)
}

/// A word or a number of a page, with what stands before it.
struct Word {
    text: String,
    before: String,
    range: std::ops::Range<usize>,
}

/// Letters around a hyphen or an apostrophe are one word, also over the end of a line.
fn words(text: &[Placed]) -> Vec<Word> {
    let mut out: Vec<Word> = Vec::new();
    let mut before = String::new();
    let mut at = 0;
    while at < text.len() {
        let c = text[at].0;
        if c == '&' {
            out.push(Word {
                text: "and".to_owned(),
                before: std::mem::take(&mut before),
                range: at..at + 1,
            });
            at += 1;
            continue;
        }
        if !c.is_alphanumeric() {
            before.push(c);
            at += 1;
            continue;
        }
        let start = at;
        let mut word = String::new();
        let mut end = at;
        while at < text.len() {
            let c = text[at].0;
            if c.is_alphanumeric() {
                word.push(c);
                at += 1;
                end = at;
                continue;
            }
            // An accent of its own is no letter, but does not end a word either.
            if squashed(&c.to_string()).is_empty() && c.is_alphabetic() {
                at += 1;
                continue;
            }
            let is_broken = c == '-' && text.get(at + 1).is_some_and(|(c, _, _)| *c == ' ');
            let next = at + 1 + usize::from(is_broken);
            let joins = "-'\u{2019}\u{2010}".contains(c)
                && word.ends_with(char::is_alphabetic)
                && text.get(next).is_some_and(|(c, _, _)| c.is_alphabetic())
                && (!is_broken || text[at].1 != text[next].1);
            if !joins {
                break;
            }
            at = next;
        }
        at = end;
        out.push(Word {
            text: squashed(&word),
            before: std::mem::take(&mut before),
            range: start..end,
        });
    }
    out
}

/// "1843" or the "1843a" that tells it from another of the same authors and year.
fn is_year(word: &str) -> bool {
    let digits = word.trim_end_matches(|c: char| c.is_ascii_lowercase());
    digits.len() == 4 && word.len() <= 5 && digits.bytes().all(|b| b.is_ascii_digit())
}

/// Names and year as [`named`] looks for them, None when the entry does not say both.
fn name_key(entry: &Entry, parsed: Option<&ParsedEntry>) -> Option<String> {
    let parsed = parsed?;
    let year = parsed.year?.to_string();
    let title = entry
        .mended
        .find(&parsed.title)
        .unwrap_or(entry.mended.len());
    let names: Vec<String> = parsed.authors.iter().map(|a| surname(&a.name)).collect();
    let is_shortened = entry.mended[..title].to_lowercase().contains("et al");
    let names = match names.as_slice() {
        [one] if !is_shortened => one.clone(),
        [one, other] if !is_shortened => format!("{one} and {other}"),
        [first, ..] => format!("{first} et al"),
        [] => return None,
    };
    let letter = entry.mended.match_indices(&year).find_map(|(at, _)| {
        let mut rest = entry.mended[at + year.len()..].chars();
        let letter = rest.next().filter(char::is_ascii_lowercase)?;
        (!rest.next().is_some_and(char::is_alphanumeric)).then_some(letter)
    });
    let letter = letter.map(String::from).unwrap_or_default();
    Some(format!("{names} {year}{letter}"))
}

/// The names of an entry followed by its year, and the years after it of the same names.
fn named(text: &[Placed], keys: &Keys) -> Vec<Found> {
    let words = words(text);
    let word = |i: usize| words.get(i).map_or("", |word| word.text.as_str());
    let is_plain = |i: usize| words[i].before.trim().is_empty();
    let mut out = Vec::new();
    for i in 0..words.len() {
        // The last of several names is not a citation of its own.
        let ends_a_list = i > 1
            && word(i - 1) == "and"
            && is_plain(i)
            && !is_year(word(i - 2))
            && word(i + 1) != "et";
        if ends_a_list || word(i).starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let (names, mut at) = match (word(i + 1), word(i + 2)) {
            ("et", "al") => (format!("{} et al", word(i)), i + 3),
            ("and", other) => (format!("{} and {other}", word(i)), i + 3),
            _ => (word(i).to_owned(), i + 1),
        };
        let mut from = words[i].range.start;
        while at < words.len() && is_year(word(at)) {
            let between = words[at].before.as_str();
            let is_next = match from == words[i].range.start {
                true => between.chars().all(|c| " ,.([".contains(c)) && !between.is_empty(),
                false => between.trim() == ",",
            };
            let Some(ordinal) = keys
                .only(&format!("{names} {}", word(at)))
                .filter(|_| is_next)
            else {
                break;
            };
            out.push((ordinal, from..words[at].range.end));
            at += 1;
            from = words.get(at).map_or(0, |word| word.range.start);
        }
    }
    out
}

/// The printed citations outside of the list, as far as each fits exactly one entry.
pub(super) fn read(
    document: &TextPages<'_>,
    lists: &[list::List<'_>],
    entries: &[Entry],
    parsed: &[Option<&ParsedEntry>],
) -> Result<Vec<Mark>, CoreError> {
    let labels: Vec<Option<u32>> = entries.iter().map(|entry| label(&entry.text)).collect();
    let is_numbered = !labels.is_empty() && labels.iter().all(Option::is_some);
    let mut keys = Keys::of((0..).zip(entries.iter().zip(&labels).zip(parsed)).map(
        |(ordinal, ((entry, label), parsed))| {
            let key = match is_numbered {
                true => label.map(|number| number.to_string()),
                false => name_key(entry, *parsed),
            };
            (ordinal, key)
        },
    ));
    if is_numbered {
        let is_own = |list: &list::List<'_>| {
            let (page, line) = list.starts[0];
            let own = (page, list.pages[&page][line].bounds);
            entries.iter().any(|entry| entry.lines.contains(&own))
        };
        let others: Vec<&list::List<'_>> = lists.iter().filter(|list| !is_own(list)).collect();
        keys = keys.without_others(parsed, &others);
    }
    let mut listed: HashMap<i32, Vec<Bounds>> = HashMap::new();
    for (page, bounds) in entries.iter().flat_map(|entry| &entry.lines) {
        listed.entry(*page).or_default().push(*bounds);
    }
    for (page, line) in lists.iter().flat_map(|list| list.lines()) {
        listed.entry(page).or_default().push(line.bounds);
    }
    let mut out = Vec::new();
    for page in 1..=document.page_count() {
        let mut lines: Vec<&TextLine> = document.lines(page)?.iter().collect();
        if let Some(listed) = listed.get(&page) {
            lines.retain(|line| !listed.contains(&line.bounds));
        }
        let text = characters(&lines);
        let found = match is_numbered {
            true => numbered(&text, &keys),
            false => named(&text, &keys),
        };
        out.extend(found.into_iter().map(|(ordinal, range)| Mark {
            ordinal,
            page,
            boxes: boxes(&lines, &text[range]),
        }));
    }
    Ok(out)
}
