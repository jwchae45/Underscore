//! The parts of printed bibliography entries, by the one style their list is set in.

use crate::references::{Author, ReferenceKind};
use crate::venues;
use serde::{Deserialize, Serialize};

/// What the text of an entry says about the work it cites.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedEntry {
    pub title: String,
    pub authors: Vec<Author>,
    pub year: Option<i32>,
    pub venue: Option<String>,
    pub url: Option<String>,
    pub kind: Option<ReferenceKind>,
}

/// How a list writes the name of Ada K. Lovelace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Names {
    /// `Ada K. Lovelace, Charles Babbage, and ...`
    Natural,
    /// `Lovelace, A. K.; Babbage, C.; and ...`
    Semicolons,
    /// `Lovelace, A. K., Babbage, C., and ...`
    Reversed,
    /// `Lovelace AK, Babbage C, ...`
    Initials,
    /// `Lovelace,A.K., Babbage,C. and ...`
    Joined,
}

/// What stands between the authors and the title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Before {
    /// `Lovelace. Title.`
    Stop,
    /// `Lovelace. 1843. Title.` or `Lovelace (1843). Title.`
    Year,
    /// `Lovelace, "Title,"` or `Lovelace. "Title".`
    Quote,
    /// `Lovelace: Title.`
    Colon,
    /// `Lovelace, Title, Journal 12 (1843) 34.`, where only the numbers tell the title's end.
    Comma,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Style {
    names: Names,
    before: Before,
}

/// The style most entries of a list are set in, when that is more than half of them.
pub(crate) fn style_of<'a>(entries: impl Iterator<Item = &'a str> + Clone) -> Option<Style> {
    let count = entries.clone().count();
    let (fitting, style) = best_of(entries);
    (fitting * 2 > count).then_some(style)
}

/// The style that fits most of some texts, the first of several that do, and how many.
pub(super) fn best_of<'a>(entries: impl Iterator<Item = &'a str>) -> (usize, Style) {
    let entries: Vec<&str> = entries.collect();
    let before = [
        Before::Quote,
        Before::Year,
        Before::Stop,
        Before::Colon,
        Before::Comma,
    ];
    let names = [
        Names::Natural,
        Names::Semicolons,
        Names::Reversed,
        Names::Initials,
        Names::Joined,
    ];
    let styles = before
        .into_iter()
        .flat_map(|before| names.map(|names| Style { names, before }));
    // Only the style with the fewest misses goes on, so most are left after a few entries.
    let mut open: Vec<(usize, usize, Style)> = styles.map(|style| (0, 0, style)).collect();
    loop {
        let (misses, seen, style) = open.iter_mut().min_by_key(|(misses, ..)| *misses).unwrap();
        let Some(entry) = entries.get(*seen) else {
            return (entries.len() - *misses, *style);
        };
        *misses += usize::from(!style.fits(entry));
        *seen += 1;
    }
}

impl Style {
    pub(super) fn fits(self, entry: &str) -> bool {
        self.split(entry).is_some()
    }

    /// The parts of an entry, None when it is not set in this style. The address of a link in it
    /// is whole where the printed one is broken over lines.
    pub(crate) fn read(self, entry: &str, link: Option<&str>) -> Option<ParsedEntry> {
        let (authors, year, title, tail) = self.split(entry)?;
        let (tail, printed_url) = without_addresses(tail);
        let url = link.map(str::to_owned).or(printed_url);
        let has_venue = !tail.starts_with(NO_VENUE);
        Some(ParsedEntry {
            title: title.to_owned(),
            authors,
            year: year.or_else(|| match self.before {
                // "149B (1984) 117" can be followed by the year of another edition.
                Before::Comma => years(&tail).next(),
                _ => years(&tail).next_back(),
            }),
            venue: has_venue.then(|| venue(&tail)).flatten(),
            kind: has_venue.then(|| kind(&tail, url.as_deref())).flatten(),
            url,
        })
    }

    /// The authors, the year next to them or the title, the title, and the text after it.
    fn split(self, entry: &str) -> Option<(Vec<Author>, Option<i32>, &str, &str)> {
        let entry = without_label(entry.trim());
        let (authors, year, rest) = self.split_authors(entry)?;
        let (title, tail) = match self.before {
            Before::Quote => quoted(rest)?,
            Before::Comma => uncounted(rest)?,
            _ => sentence(rest),
        };
        let (title, own_year) = without_year(title);
        let title = title.trim_matches(|c: char| c == ',' || c == '.' || c.is_whitespace());
        let is_title = title.contains(|c: char| c.is_alphabetic())
            && !title.starts_with("In ")
            && !is_address(title);
        is_title.then_some((authors, year.or(own_year), title, tail))
    }

    /// The authors, the year when it stands before the title, and the text from the title on.
    fn split_authors(self, entry: &str) -> Option<(Vec<Author>, Option<i32>, &str)> {
        let ends: &[&str] = match self.before {
            Before::Stop => &[". "],
            Before::Year => &[". ", " (", ", "],
            Before::Quote => &[", ", ". ", " "],
            Before::Colon => &[": "],
            Before::Comma => &[", "],
        };
        let last = names_end(entry);
        let mut candidates: Vec<(usize, &str)> = ends
            .iter()
            .flat_map(|end| {
                entry
                    .match_indices(end)
                    .take_while(|(at, _)| *at <= last)
                    .map(|(at, end)| (at, &entry[at + end.len()..]))
            })
            .collect();
        candidates.sort_by_key(|(at, _)| *at);
        candidates.into_iter().find_map(|(at, rest)| {
            let (year, rest) = match self.before {
                Before::Year => {
                    let (year, rest) = leading_year(rest)?;
                    (Some(year), rest)
                }
                Before::Quote => (None, quoted(rest).map(|_| rest)?),
                // Only a part of a name was read when an initial or another name goes on.
                Before::Stop | Before::Colon | Before::Comma => {
                    let goes_on = starts_with_initial(rest)
                        || rest.starts_with("et al")
                        || JOINTS.iter().any(|joint| rest.starts_with(joint))
                        || leading_year(rest).is_some();
                    (None, (!goes_on).then_some(rest)?)
                }
            };
            // The stop after "Lovelace, A." is the initial's as well.
            let end = at + usize::from(entry[at..].starts_with('.'));
            let authors = self.names.read(&entry[..end])?;
            // Commas also stand between names, which only their initials tell from a title.
            let is_told = self.before != Before::Comma
                || authors
                    .iter()
                    .all(|author| starts_with_initial(&author.name));
            is_told.then_some((authors, year, rest))
        })
    }
}

/// An entry that is only a name and an address, as "The Lovelace blog. URL https://...", which no
/// style has.
pub(crate) fn read_page(entry: &str, link: Option<&str>) -> Option<ParsedEntry> {
    let (name, printed_url) = without_addresses(without_label(entry.trim()));
    let url = link.map(str::to_owned).or(Some(printed_url?));
    let (title, year) = without_year(name.trim_end_matches(['.', ',', ' ']));
    let is_one = title.contains(char::is_alphabetic) && !title.contains(". ");
    is_one.then(|| ParsedEntry {
        title: title.to_owned(),
        authors: Vec::new(),
        year,
        venue: None,
        kind: kind("", url.as_deref()),
        url,
    })
}

/// Google Scholar has this as the journal of the lectures that introduced RMSProp, and lists of
/// references have it from there.
const NO_VENUE: &str = "Cited on, ";
const JOINTS: [&str; 3] = ["and ", "AND ", "& "];
const OPENING_QUOTES: [char; 2] = ['"', '\u{201C}'];
const CLOSING_QUOTES: [char; 2] = ['"', '\u{201D}'];
/// The longest names have particles, as in "Maria de los Angeles Garcia Lopez".
const MAX_NAME_WORDS: usize = 6;
const MAX_ORGANIZATION_WORDS: usize = 4;

impl Names {
    fn read(self, text: &str) -> Option<Vec<Author>> {
        let text = text.trim().trim_end_matches(',');
        let last = text.split_whitespace().next_back().unwrap_or_default();
        let text = match text.strip_suffix('.') {
            Some(names) if !is_initial(last) && !last.eq_ignore_ascii_case("al.") => names,
            _ => text,
        };
        let shortened = ["et al.", "et al", "ET AL.", "ET AL", "and others"]
            .iter()
            .find_map(|others| text.strip_suffix(others));
        let list = shortened
            .unwrap_or(text)
            .trim()
            .trim_end_matches([',', ';']);
        let names = match self {
            _ if shortened.is_none() && is_organization(list) => vec![list.to_owned()],
            Names::Natural => {
                let names = parts(list, &[", "]);
                match names.as_slice() {
                    [one] if shortened.is_none() => is_full_name(one) || is_organization(one),
                    _ => names.iter().all(|name| is_full_name(name)),
                }
                .then(|| names.into_iter().map(str::to_owned).collect())?
            }
            Names::Semicolons => {
                let names = parts(list, &["; "]);
                names
                    .iter()
                    .map(|name| reversed(name))
                    .collect::<Option<_>>()?
            }
            Names::Reversed => {
                let parts = parts(list, &[", "]);
                let pairs = parts.chunks_exact(2);
                if !pairs.remainder().is_empty() {
                    return None;
                }
                pairs
                    .map(|pair| reversed(&format!("{}, {}", pair[0], pair[1])))
                    .collect::<Option<_>>()?
            }
            Names::Initials => {
                let names = parts(list, &[", "]);
                names
                    .iter()
                    .map(|name| initialled(name))
                    .collect::<Option<_>>()?
            }
            Names::Joined => {
                let names = parts(list, &[", "]);
                names
                    .iter()
                    .map(|name| reversed(&name.replacen(',', ", ", 1)))
                    .collect::<Option<_>>()?
            }
        };
        let capitalized = names.iter().filter(|name| is_capitalized(name)).count();
        if names.is_empty() || capitalized * 2 <= names.len() {
            return None;
        }
        let last = names.len() - 1;
        Some(
            names
                .into_iter()
                .enumerate()
                .map(|(i, name)| Author {
                    position: match i {
                        0 => "first",
                        _ if i == last && shortened.is_none() => "last",
                        _ => "middle",
                    }
                    .to_owned(),
                    name: name.replace('*', ""),
                })
                .collect(),
        )
    }
}

/// A list split at its commas or semicolons and at the word before its last item.
fn parts<'a>(list: &'a str, separators: &[&str]) -> Vec<&'a str> {
    let mut parts = vec![list];
    for separator in separators.iter().chain(&[" and ", " AND ", " & "]) {
        parts = parts
            .into_iter()
            .flat_map(|part| part.split(separator))
            .map(|part| {
                let part = part.trim().trim_end_matches([',', ';']);
                let joint = JOINTS.iter().find_map(|joint| part.strip_prefix(joint));
                joint.unwrap_or(part)
            })
            .filter(|part| !part.is_empty())
            .collect();
    }
    parts
}

fn is_name_character(c: char) -> bool {
    c.is_alphabetic() || " .-'*\u{2019}\u{2010}\u{2011}".contains(c)
}

/// How far the authors at the start of a text can go at most: up to a character that no list of
/// names has, or over the words of an organization, whose name can have any.
fn names_end(text: &str) -> usize {
    let is_foreign = |c: char| !is_name_character(c) && !c.is_whitespace() && !",;&".contains(c);
    let names = text.find(is_foreign).unwrap_or(text.len());
    let words = text.split_whitespace().take(MAX_ORGANIZATION_WORDS);
    let organization = words.last().map_or(0, |word| {
        word.as_ptr() as usize - text.as_ptr() as usize + word.len()
    });
    names.max(organization)
}

fn is_initial(word: &str) -> bool {
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    letters.len() == 1 || word.trim_end_matches('.').contains('.')
}

fn starts_with_initial(text: &str) -> bool {
    let mut characters = text.chars();
    characters.next().is_some_and(char::is_uppercase) && characters.next() == Some('.')
}

fn is_capitalized(name: &str) -> bool {
    let last = name.split_whitespace().next_back();
    last.is_some_and(|word| word.contains(char::is_uppercase))
}

/// Given names and a surname, which is not an initial.
fn is_full_name(name: &str) -> bool {
    let words: Vec<&str> = name.split_whitespace().collect();
    (2..=MAX_NAME_WORDS).contains(&words.len())
        && name.chars().all(is_name_character)
        && words.last().is_some_and(|word| !is_initial(word))
}

/// The one author of a work of nobody in particular, as in "OpenAI" or "AI@Meta".
fn is_organization(name: &str) -> bool {
    let words = name.split_whitespace().take(MAX_ORGANIZATION_WORDS + 1);
    let words: Vec<&str> = words.collect();
    (1..=MAX_ORGANIZATION_WORDS).contains(&words.len())
        && name.chars().count() > 2
        && !name.contains([':', ',', '?'])
        && words
            .iter()
            .all(|word| word.starts_with(char::is_uppercase) && !is_initial(word))
}

/// "Lovelace, Ada K." as "Ada K. Lovelace".
fn reversed(name: &str) -> Option<String> {
    let (surname, given) = name.split_once(", ")?;
    let is_name = |part: &str| !part.is_empty() && part.chars().all(is_name_character);
    let is_short = |part: &str| part.split_whitespace().count() < MAX_NAME_WORDS;
    let is_reversed = is_name(surname)
        && is_name(given)
        && is_short(surname)
        && is_short(given)
        && !surname.split_whitespace().any(is_initial)
        && given.starts_with(char::is_uppercase);
    is_reversed.then(|| format!("{given} {}", in_lower_case(surname)))
}

/// "Lovelace AK" as "AK Lovelace".
fn initialled(name: &str) -> Option<String> {
    // The stop after "Lovelace A." ends the names.
    let (surname, initials) = name.trim_end_matches('.').rsplit_once(' ')?;
    let is_initials =
        (1..=3).contains(&initials.len()) && initials.chars().all(|c| c.is_ascii_uppercase());
    let is_name = surname.chars().all(is_name_character) && surname.chars().count() > 1;
    (is_initials && is_name).then(|| format!("{initials} {surname}"))
}

/// A name set in capitals throughout, as ACM did, with only its first letters left so.
fn in_lower_case(name: &str) -> String {
    if name.contains(char::is_lowercase) {
        return name.to_owned();
    }
    let mut is_inside = false;
    name.chars()
        .map(|c| {
            let c = if is_inside { lower(c) } else { c };
            is_inside = c.is_alphabetic();
            c
        })
        .collect()
}

fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The entry without the number or key it is listed under.
fn without_label(entry: &str) -> &str {
    let label = entry
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
        .and_then(|(key, rest)| Some((key, rest.trim_start_matches('.').strip_prefix(' ')?)));
    let in_parentheses = || {
        let (number, rest) = entry.strip_prefix('(')?.split_once(") ")?;
        let is_number = !number.is_empty() && number.chars().all(|c| c.is_ascii_digit());
        is_number.then_some((number, rest))
    };
    let number = || {
        entry
            .split_once(". ")
            .filter(|(number, _)| !number.is_empty() && number.chars().all(|c| c.is_ascii_digit()))
    };
    let label = label.or_else(in_parentheses).or_else(number);
    label.map_or(entry, |(_, rest)| rest.trim())
}

fn year(text: &str) -> Option<i32> {
    let digits = text.strip_suffix(|c: char| c.is_ascii_lowercase());
    let digits = digits.unwrap_or(text);
    (digits.len() == 4 && digits.chars().all(|c| c.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
        .filter(|year| (1500..2100).contains(year))
}

/// The year a text starts with, and the text after it.
fn leading_year(text: &str) -> Option<(i32, &str)> {
    let text = text.strip_prefix('(').unwrap_or(text);
    let end = text.find(|c: char| !c.is_ascii_alphanumeric())?;
    let year = year(&text[..end])?;
    let rest = text[end..].trim_start_matches([')', '.', ',', ':']);
    rest.strip_prefix(' ').map(|rest| (year, rest))
}

/// The words before the number of a volume, an issue or a page.
const COUNTS: [&str; 10] = [
    "volume", "vol", "pages", "page", "pp", "number", "no", "issue", "chapter", "series",
];

/// Something is published in what these introduce, so a title is over before them.
const TAILS: [&str; 10] = [
    "In ",
    "In: ",
    "arXiv",
    "ArXiv",
    "CoRR",
    "URL ",
    "http",
    "doi",
    "Proceedings of ",
    "Advances in ",
];

fn starts_tail(text: &str) -> bool {
    let first = text.split([' ', '.']).next().unwrap_or_default();
    TAILS.iter().any(|tail| text.starts_with(tail)) || COUNTS.contains(&first)
}

/// The first sentence of a text and what follows it.
fn sentence(text: &str) -> (&str, &str) {
    for (at, stop) in text.match_indices(['.', '?', '!']) {
        let Some(rest) = text[at + 1..].strip_prefix(' ') else {
            continue;
        };
        let rest = rest.trim_start();
        let before = text[..at]
            .split_whitespace()
            .next_back()
            .unwrap_or_default();
        let goes_on = !starts_tail(rest)
            && if rest.starts_with(char::is_lowercase) {
                stop == "." || !rest.starts_with("in ")
            } else if stop == "." {
                is_initial(before)
            } else {
                // A second sentence is the title's when it names no volume, page or year.
                let next = rest.split(". ").next().unwrap_or_default();
                next.len() < rest.len() && !next.split_whitespace().any(is_number)
            };
        if !goes_on {
            let end = if stop == "." { at } else { at + 1 };
            return (&text[..end], rest);
        }
    }
    (text.strip_suffix('.').unwrap_or(text), "")
}

fn quoted(text: &str) -> Option<(&str, &str)> {
    // IEEE sets each quote as two single ones.
    let (title, rest) = match text.strip_prefix("\u{2018}\u{2018}") {
        Some(text) => text.split_once("\u{2019}\u{2019}")?,
        None => text
            .strip_prefix(OPENING_QUOTES)?
            .split_once(CLOSING_QUOTES)?,
    };
    Some((title, rest.trim_start_matches([',', '.', ' '])))
}

/// The title before the part that has the volume and the year, the year alone or an arXiv id.
fn uncounted(text: &str) -> Option<(&str, &str)> {
    let mut starts = text
        .match_indices(", ")
        .map(|(at, joint)| (at, at + joint.len()));
    let (end, tail) = starts.find(|(_, from)| {
        let part = text[*from..].split(", ").next().unwrap_or_default();
        let has_date = part.split_once(" (").is_some_and(|(_, date)| {
            let date = date.split([')', ' ']).next().unwrap_or_default();
            year(date).is_some() || is_month(date)
        });
        let is_id = part.starts_with("arXiv:") || part.contains('/') && !part.contains(' ');
        has_date || is_id || year(part.trim_end_matches('.')).is_some()
    })?;
    let (title, rest) = sentence(&text[..end]);
    match rest {
        "" => Some((title, &text[tail..])),
        _ => Some((title, &text[title.len() + 1..])),
    }
}

const MONTHS: [&str; 12] = [
    "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
];

fn is_month(word: &str) -> bool {
    let word = word.to_lowercase();
    word.len() >= 3 && MONTHS.iter().any(|month| word.starts_with(month))
}

fn is_month_number(word: &str) -> bool {
    word.parse()
        .is_ok_and(|month: u32| (1..=12).contains(&month))
}

/// "Layer normalization, 2016" without its year.
fn without_year(title: &str) -> (&str, Option<i32>) {
    let Some((title_only, date)) = title.rsplit_once(", ") else {
        return (title, None);
    };
    let mut words = date.split_whitespace();
    match (words.next_back().and_then(year), words.next(), words.next()) {
        (Some(year), None, None) => (title_only, Some(year)),
        (Some(year), Some(month), None) if is_month(month) || is_month_number(month) => {
            (title_only, Some(year))
        }
        _ => (title, None),
    }
}

fn is_address(text: &str) -> bool {
    ["http://", "https://", "www."]
        .iter()
        .any(|start| text.starts_with(start))
}

/// What says where a work is on the web or in a register, not where it was published.
fn without_addresses(tail: &str) -> (String, Option<String>) {
    let tail = &tail
        .replace("https: //", "https://")
        .replace("http: //", "http://");
    let mut kept: Vec<&str> = Vec::new();
    let mut url: Option<String> = None;
    let mut is_register = false;
    let mut is_broken = false;
    for word in tail.split_whitespace() {
        // A line can end after any of these signs of an address.
        if std::mem::take(&mut is_broken) && !word.starts_with(char::is_uppercase) {
            is_broken = word.ends_with(['/', '?', '=', '_', '&']);
            if let Some(url) = &mut url {
                url.push_str(word.trim_end_matches(['.', ',', ';']));
            }
            continue;
        }
        let bare = word.trim_matches(|c: char| "()[]<>,;".contains(c));
        if let Some(at) = ["https://", "http://", "www."]
            .iter()
            .find_map(|s| bare.find(s))
        {
            let next =
                tail[word.as_ptr() as usize - tail.as_ptr() as usize + word.len()..].trim_start();
            is_broken = word.ends_with(['/', '?', '=', '_', '&'])
                || word.ends_with('.') && next.starts_with(char::is_lowercase);
            if url.is_some() {
                is_broken = false;
            }
            let address = &bare[at..];
            url.get_or_insert_with(|| match is_broken {
                true => address.to_owned(),
                false => address.trim_end_matches('.').to_owned(),
            });
        } else if matches!(bare, "URL" | "URL:" | "Internet" | "Online") {
        } else if matches!(bare, "doi:" | "DOI:" | "ISSN" | "ISBN") {
            is_register = true;
            continue;
        } else if !(is_register && bare.contains(|c: char| c.is_ascii_digit())) {
            kept.push(word);
        }
        is_register = false;
    }
    (kept.join(" "), url)
}

/// The years that stand for themselves, not in a range of pages or in an arXiv id.
fn years(tail: &str) -> impl DoubleEndedIterator<Item = i32> + '_ {
    tail.split(|c: char| c.is_whitespace() || "(),;[]".contains(c))
        .filter_map(|word| year(word.trim_end_matches('.')))
}

fn is_number(word: &str) -> bool {
    let word = word.trim_matches(|c: char| "().,".contains(c));
    word.starts_with(|c: char| c.is_ascii_digit())
}

/// Whether a part of the text after a title counts issues, pages or years.
fn is_count(part: &str) -> bool {
    let first = part.split([' ', '.']).next().unwrap_or_default();
    let first = first.trim_matches(|c: char| "().,".contains(c));
    // "2017 14th IAPR International Conference" is a name.
    let is_word = |word: &&str| word.len() > 3 && word.chars().all(char::is_alphabetic);
    let has_name = part.split_whitespace().filter(is_word).count() > 1;
    first.starts_with(|c: char| c.is_ascii_digit()) && !has_name
        || is_month(first) && part.contains(|c: char| c.is_ascii_digit())
        || COUNTS.contains(&first.to_lowercase().as_str())
}

fn without_in(tail: &str) -> &str {
    let starts = ["In: ", "In ", "in "];
    let inner = starts.iter().find_map(|word| tail.strip_prefix(word));
    inner.unwrap_or(tail)
}

/// The name of the conference, journal, book or publisher.
fn venue(tail: &str) -> Option<String> {
    let text = without_in(tail);
    let text = ["(eds.), ", "(eds.). ", "(ed.), ", "editors, ", "editor, "]
        .iter()
        .find_map(|editors| text.split_once(editors))
        .map_or(text, |(_, text)| text);
    if is_preprint(text) {
        return None;
    }
    let mut name = String::new();
    for part in text.split(", ") {
        if is_count(part) || part.starts_with('[') {
            break;
        }
        if !name.is_empty() {
            name.push_str(", ");
        }
        name.push_str(part);
    }
    // "Inf. Softw. Technol." is one name, "Proceedings of ACL. Online" is not.
    let is_short = |piece: &str| {
        let is_word = |word: &str| word.chars().filter(|c| c.is_uppercase()).count() == 1;
        let last = piece.split_whitespace().next_back();
        piece.split_whitespace().count() <= 3
            && piece
                .split_whitespace()
                .all(|word| word.starts_with(char::is_uppercase))
            && last.is_some_and(is_word)
    };
    let pieces: Vec<&str> = name.trim_end_matches('.').split(". ").collect();
    if !pieces.iter().rev().skip(1).all(|piece| is_short(piece)) {
        name = sentence(&name).0.to_owned();
    }
    if let Some((before, _)) = name.split_once(" (").filter(|(_, date)| {
        is_month(date) || year(date.split(')').next().unwrap_or_default()).is_some()
    }) {
        name = before.to_owned();
    }
    // "ACM Transactions on Graphics 38, 6 (2019)" has the volume in the first part.
    let words: Vec<&str> = name.split_whitespace().collect();
    let counts = words.iter().rev().take_while(|w| is_number(w)).count();
    let name = words[..words.len() - counts].join(" ");
    let name =
        name.trim_matches(|c: char| ".,;:\u{201C}\u{201D}\"".contains(c) || c.is_whitespace());
    name.contains(char::is_alphabetic).then(|| name.to_owned())
}

fn is_preprint(text: &str) -> bool {
    let text = text.to_lowercase();
    // "hep-th/0509212", as arXiv numbered until 2007.
    let first = text.split([' ', ',']).next().unwrap_or_default();
    let is_old_id = first
        .trim_end_matches('.')
        .split_once('/')
        .is_some_and(|(archive, number)| {
            archive.starts_with(|c: char| c.is_ascii_lowercase())
                && number.len() == 7
                && number.chars().all(|c| c.is_ascii_digit())
        });
    ["arxiv", "corr,", "corr ", "biorxiv", "medrxiv"]
        .iter()
        .any(|archive| text.starts_with(archive))
        || is_old_id
}

/// What an entry says it is, None when it does not say it.
fn kind(tail: &str, url: Option<&str>) -> Option<ReferenceKind> {
    let is_in = tail.starts_with("In ") || tail.starts_with("In: ") || tail.starts_with("in ");
    let lower = tail.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| lower.contains(word));
    let words = || lower.split(|c: char| !c.is_alphanumeric());
    if is_preprint(without_in(tail)) {
        return Some(ReferenceKind::Preprint);
    }
    if has(&["thesis", "dissertation"]) {
        return Some(ReferenceKind::Thesis);
    }
    if has(&["technical report", "tech. rep"]) {
        return Some(ReferenceKind::Report);
    }
    if let Some(kind) = venue(tail).and_then(|name| venues::kind_of(&name)) {
        return Some(kind);
    }
    let is_meeting = has(&[
        "proceedings",
        "conference",
        "symposium",
        "workshop",
        "findings of",
        "neural information processing",
    ]);
    if is_meeting || is_in && venue(tail).is_some_and(|name| is_acronym(&name)) {
        return Some(ReferenceKind::Conference);
    }
    // "D 100 (2019) 066006" is a volume of a journal and its year.
    let words_of: Vec<&str> = tail.split_whitespace().collect();
    let has_volume = words_of.windows(2).any(|pair| {
        let date = pair[1].strip_prefix('(').unwrap_or_default();
        let date = date.trim_end_matches(|c: char| "),.:;".contains(c));
        pair[0].contains(|c: char| c.is_ascii_digit()) && (year(date).is_some() || is_month(date))
    });
    if has_volume || has(&["journal", "transactions"]) {
        return Some(ReferenceKind::Journal);
    }
    if is_in {
        return None;
    }
    // "39(3/4):324", "vol. 37" and "38, 6 (2019)" count the issues of a journal.
    let has_issue = tail.split_whitespace().any(|word| {
        let digits = word.trim_start_matches(|c: char| c.is_ascii_digit());
        digits.len() < word.len() && digits.starts_with(['(', ':'])
    });
    if has_issue || words().any(|word| word == "vol" || word == "volume") {
        return Some(ReferenceKind::Journal);
    }
    if words().any(|word| ["press", "publisher", "publishers", "publishing"].contains(&word)) {
        return Some(ReferenceKind::Book);
    }
    // OpenReview has papers of every kind.
    let url = url.filter(|url| venue(tail).is_none() && !url.contains("openreview.net/"))?;
    Some(match url {
        _ if url.contains("arxiv.org/") => ReferenceKind::Preprint,
        _ if url.contains("github.com/") => ReferenceKind::Software,
        _ => ReferenceKind::Web,
    })
}

/// "NeurIPS" and "ICML 2019", as conferences are called.
fn is_acronym(name: &str) -> bool {
    let first = name.split_whitespace().next().unwrap_or_default();
    let rest_is_year = name
        .split_whitespace()
        .skip(1)
        .all(|word| year(word).is_some());
    rest_is_year && first.chars().filter(|c| c.is_uppercase()).count() >= 3
}
