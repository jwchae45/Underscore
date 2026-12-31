//! Which work each bibliography entry is.

use super::client::{MAX_OR_VALUES_PER_FILTER, MOST_COMPLETIONS};
use super::model::Work;
use super::{broken_off, OpenAlex};
use crate::error::CoreError;
use crate::extraction::{CitedWork, ParsedEntry, Reference};
use crate::identifiers::{identifier_from, Identifier};
use crate::semantic_scholar::CitedPaper;
use std::collections::{BTreeSet, HashSet};
use tokio::task::JoinSet;
use unicode_normalization::UnicodeNormalization;

/// The accents TeX prints as characters of their own.
const SPACING_ACCENTS: std::ops::RangeInclusive<char> = '\u{2B0}'..='\u{2FF}';

/// The letters and digits of a text in one case and without accents, each with the place in the
/// text it comes from. A line break inside a word changes nothing about them.
fn letters(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    text.char_indices()
        .filter(|(_, c)| !SPACING_ACCENTS.contains(c))
        .flat_map(|(at, c)| {
            c.nfkd()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .map(move |c| (at, c))
        })
}

pub(crate) fn squashed(text: &str) -> String {
    letters(text).map(|(_, c)| c).collect()
}

/// "Lovelace, Ada" and "Ada Lovelace" are both Lovelace.
pub(crate) fn surname(name: &str) -> String {
    squashed(match name.split_once(',') {
        Some((surname, _)) => surname,
        None => name.split_whitespace().next_back().unwrap_or_default(),
    })
}

/// "Lovelace, Ada" is printed as "Ada Lovelace".
pub(super) fn full_name(name: &str) -> String {
    match name.split_once(',') {
        Some((surname, given)) => squashed(given) + &squashed(surname),
        None => squashed(name),
    }
}

/// Text as the PDF prints it.
pub(super) struct Printed {
    text: String,
    letters: String,
    /// For each byte of `letters`, the byte of `text` its character starts at.
    origins: Vec<usize>,
}

impl Printed {
    pub(super) fn new(text: &str) -> Printed {
        let mut squashed = String::new();
        let mut origins = Vec::new();
        for (at, c) in letters(text) {
            squashed.push(c);
            origins.resize(squashed.len(), at);
        }
        Printed {
            text: text.to_owned(),
            letters: squashed,
            origins,
        }
    }

    /// The text before and after each occurrence of some letters.
    fn around<'a>(&'a self, letters: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.letters.match_indices(letters).map(|(at, found)| {
            let last = self.origins[at + found.len() - 1];
            let end = last + self.text[last..].chars().next().map_or(0, char::len_utf8);
            (&self.text[..self.origins[at]], &self.text[end..])
        })
    }

    /// Whether the title stands here whole, not as a part of a longer one.
    pub(super) fn has_title(&self, title: &str) -> bool {
        !title.is_empty()
            && self
                .around(title)
                .any(|(before, after)| stands_apart(before.trim_end(), after.trim_start()))
    }

    /// Whether the title takes up whole lines, apart from marks of footnotes.
    pub(super) fn has_lines(&self, title: &str) -> bool {
        let is_mark = |c: char| c != '\n' && !c.is_alphabetic();
        !title.is_empty()
            && self.around(title).any(|(before, after)| {
                let before = before.trim_end_matches(is_mark);
                let after = after.trim_start_matches(is_mark);
                (before.is_empty() || before.ends_with('\n'))
                    && (after.is_empty() || after.starts_with('\n'))
            })
    }

    pub(super) fn is_blank(&self) -> bool {
        self.letters.is_empty()
    }

    /// Whether the name stands here, not as a part of a longer one. The number of a footnote or an
    /// affiliation can touch it.
    pub(super) fn has_name(&self, name: &str) -> bool {
        !name.is_empty()
            && self.around(name).any(|(before, after)| {
                !before.ends_with(char::is_alphabetic) && !after.starts_with(char::is_alphabetic)
            })
    }
}

fn stands_apart(before: &str, after: &str) -> bool {
    !before.ends_with(char::is_alphanumeric) && !after.starts_with(char::is_alphanumeric)
}

/// A work as one of the sources describes it.
pub(super) struct Known<T> {
    title: String,
    surnames: HashSet<String>,
    work: T,
}

impl Known<Work> {
    pub(super) fn new(work: Work) -> Known<Work> {
        Known {
            title: squashed(work.resolved_title().unwrap_or_default()),
            surnames: work.author_names().map(surname).collect(),
            work,
        }
    }

    /// A printed identifier can be cut off by a line break, or be wrong. The work it leads to
    /// counts only when the entry also has its title or one of its authors.
    pub(super) fn is_meant_by(&self, entry: &Printed) -> bool {
        entry.has_title(&self.title) || self.authors_in(entry) > 0
    }
}

impl<T> Known<T> {
    fn authors_in(&self, entry: &Printed) -> usize {
        self.surnames
            .iter()
            .filter(|name| entry.has_name(name))
            .count()
    }
}

/// The work whose title an entry prints together with one of its authors. Works that share a
/// title are told apart by the number of their authors in the entry.
fn named<'a, T>(entry: &Printed, works: &'a [Known<T>]) -> Option<&'a T> {
    works
        .iter()
        .filter(|known| entry.has_title(&known.title))
        .map(|known| (known.title.len(), known.authors_in(entry), known))
        .filter(|(_, authors, _)| *authors > 0)
        .max_by_key(|(title, authors, _)| (*title, *authors))
        .map(|(_, _, known)| &known.work)
}

fn printed_identifiers(reference: &Reference) -> Vec<Identifier> {
    let arxiv_id = reference.arxiv_id.clone().map(Identifier::ArxivId);
    let doi = reference.doi.as_deref().and_then(identifier_from);
    arxiv_id.into_iter().chain(doi).collect()
}

fn cite(reference: &mut Reference, work: &Work) {
    reference.doi = work.normalized_doi().or(reference.doi.take());
    reference.cited = Some(CitedWork {
        openalex_id: work.openalex_id().to_owned(),
        title: work.resolved_title().map(str::to_owned),
        authors: work.authors(),
        year: work.publication_year,
    });
}

fn open_entries(bibliography: &mut [Reference]) -> Vec<(Printed, &mut Reference)> {
    bibliography
        .iter_mut()
        .filter(|reference| reference.cited.is_none())
        .map(|reference| (Printed::new(&reference.raw_string), reference))
        .collect()
}

/// Cites the works of a list that entries name, by an identifier or by title and author.
fn cite_listed(listed: Vec<Work>, bibliography: &mut [Reference]) {
    let listed: Vec<Known<Work>> = listed.into_iter().map(Known::new).collect();
    for (entry, reference) in open_entries(bibliography) {
        let ids = printed_identifiers(reference);
        let work = listed
            .iter()
            .find(|known| {
                known.work.identifiers().iter().any(|id| ids.contains(id))
                    && known.is_meant_by(&entry)
            })
            .map(|known| &known.work)
            .or_else(|| named(&entry, &listed));
        if let Some(work) = work {
            cite(reference, work);
        }
    }
}

/// Looks up the identifiers each entry may have and cites the first work that is meant by it.
async fn cite_by_identifier(
    openalex: &OpenAlex<'_>,
    entries: Vec<(Printed, &mut Reference, Vec<Identifier>)>,
) -> Result<(), CoreError> {
    let asked: HashSet<&Identifier> = entries.iter().flat_map(|(_, _, ids)| ids).collect();
    let asked: Vec<Identifier> = asked.into_iter().cloned().collect();
    let found = openalex.works_by_identifier(&asked).await?;
    for (entry, reference, ids) in entries {
        let work = ids
            .iter()
            .filter_map(|id| found.get(id))
            .find(|work| Known::new((*work).clone()).is_meant_by(&entry));
        if let Some(work) = work {
            cite(reference, work);
        }
    }
    Ok(())
}

/// Finds entries in the reference list OpenAlex has of the paper, then the rest by the
/// identifiers they print. Entries found before a failure stay found.
pub(crate) async fn ask_openalex(
    openalex: &OpenAlex<'_>,
    listed: Vec<Work>,
    bibliography: &mut [Reference],
) -> Result<(), CoreError> {
    cite_listed(listed, bibliography);
    let entries = open_entries(bibliography)
        .into_iter()
        .map(|(entry, reference)| {
            let ids = printed_identifiers(reference);
            (entry, reference, ids)
        })
        .collect();
    cite_by_identifier(openalex, entries).await
}

/// Finds open entries in the reference list Semantic Scholar has of the paper, whose identifiers
/// lead to their works.
pub(crate) async fn use_semantic_scholar(
    openalex: &OpenAlex<'_>,
    listed: Vec<CitedPaper>,
    bibliography: &mut [Reference],
) -> Result<(), CoreError> {
    let listed: Vec<Known<CitedPaper>> = listed
        .into_iter()
        .map(|paper| Known {
            title: squashed(&paper.title),
            surnames: paper.authors.iter().map(|name| surname(name)).collect(),
            work: paper,
        })
        .collect();
    let mut work_ids = Vec::new();
    let entries = open_entries(bibliography)
        .into_iter()
        .filter_map(|(entry, reference)| {
            let paper = named(&entry, &listed)?;
            work_ids.extend(paper.work_id.clone());
            Some((entry, reference, paper.identifiers.clone()))
        })
        .collect();
    cite_by_identifier(openalex, entries).await?;
    cite_listed(openalex.works(&work_ids).await?, bibliography);
    Ok(())
}

/// Text as words a search for a title can match, if there are enough of them. Words that may not
/// be the title's are left out: a line break may have put a hyphen in a word, and a number may be
/// the year after the title.
pub(super) fn search_words(text: &str) -> Option<String> {
    let is_word_character = |c: char| c.is_alphanumeric() || "'\u{2019}-".contains(c);
    let words: Vec<String> = text
        .split(|c| !is_word_character(c))
        .filter(|word| word.contains(char::is_alphabetic) && !word.contains('-'))
        .map(str::to_lowercase)
        .collect();
    let is_enough = words.iter().filter(|word| word.chars().count() > 1).count() > 1;
    is_enough.then(|| words.join(" "))
}

/// The surname of a printed name as a filter can hold it.
fn search_name(name: &str) -> Option<String> {
    let last = name.split_whitespace().next_back()?;
    let is_plain = last
        .chars()
        .all(|c| c.is_alphanumeric() || "'\u{2019}-".contains(c));
    is_plain.then(|| last.to_owned())
}

/// The title of an entry, or its sentences when the title could not be read.
fn phrases(reference: &Reference) -> Vec<String> {
    if let Some(ParsedEntry { title, .. }) = &reference.parsed {
        // The hyphen of a line break belongs to no word, another one does.
        let forms = [
            title.clone(),
            title.replace('-', ""),
            title.replace('-', " "),
        ];
        let mut phrases: Vec<String> = forms.iter().filter_map(|t| search_words(t)).collect();
        phrases.dedup();
        return phrases;
    }
    reference
        .raw_string
        .replace(['?', '!'], ".")
        .split(['"', '\u{201C}', '\u{201D}', '(', ')'])
        .flat_map(|part| part.split(". "))
        .filter_map(search_words)
        .take(MAX_OR_VALUES_PER_FILTER)
        .collect()
}

/// A title up to its colon. What follows is what changes between versions of a paper.
fn main_title(title: &str) -> &str {
    title.split(':').next().unwrap_or(title).trim()
}

/// The years a work printed with this one can have. A preprint comes out before the paper.
fn years_near(year: i32) -> std::ops::RangeInclusive<i32> {
    year - 1..=year + 1
}

/// The work an entry prints with another subtitle: the same title up to the colon, the same first
/// author, all printed authors, and a year next to the printed one. None when works of different
/// titles are like that.
fn retitled<'a>(parsed: &ParsedEntry, works: &'a [Known<Work>]) -> Option<&'a Work> {
    let authors: Vec<String> = parsed.authors.iter().map(|a| surname(&a.name)).collect();
    let is_same = |known: &&Known<Work>| {
        let work = &known.work;
        let title = work.resolved_title().unwrap_or_default();
        let year = work.publication_year.zip(parsed.year);
        squashed(main_title(title)) == squashed(main_title(&parsed.title))
            && year.is_some_and(|(year, printed)| years_near(printed).contains(&year))
            && work.author_names().next().map(surname).as_ref() == authors.first()
            && authors.iter().all(|name| known.surnames.contains(name))
    };
    let mut same = works.iter().filter(is_same);
    let first = same.next()?;
    same.all(|other| other.title == first.title)
        .then_some(&first.work)
}

/// The ids of the works that have the title of an entry up to its colon in theirs, by its first
/// author and from about its year. Asking for them is free.
async fn works_near(
    openalex: &OpenAlex<'_>,
    parsed: &ParsedEntry,
) -> Result<Vec<String>, CoreError> {
    let author = parsed.authors.first().and_then(|a| search_name(&a.name));
    let Some((author, year)) = author.zip(parsed.year) else {
        return Ok(Vec::new());
    };
    let title = main_title(&parsed.title);
    openalex
        .works_called(title, &author, years_near(year))
        .await
}

/// An entry that is searched for, and the works that are near it.
struct Sought {
    at: usize,
    entry: Printed,
    near: Vec<Known<Work>>,
}

/// Searches for each open entry by its title, and cites the work whose whole title and one of
/// whose authors it prints, else the one it prints with another subtitle. The search that costs is
/// for entries the free one does not find. An entry is searched for once. What is found is kept
/// as it comes.
pub(crate) async fn search_titles(
    openalex: &OpenAlex<'_>,
    paper_key: &str,
    bibliography: &mut [Reference],
) -> Result<(), CoreError> {
    let open: Vec<Sought> = bibliography
        .iter()
        .enumerate()
        .filter(|(_, reference)| reference.cited.is_none() && !reference.is_searched)
        .map(|(at, reference)| Sought {
            at,
            entry: Printed::new(&reference.raw_string),
            near: Vec::new(),
        })
        .collect();
    let left = search_near(openalex, paper_key, bibliography, open).await?;

    let mut asked = JoinSet::new();
    for sought in left {
        let core = openalex.core.clone();
        let phrases = phrases(&bibliography[sought.at]);
        asked.spawn(async move { (sought, core.openalex().works_titled(&phrases).await) });
    }
    while let Some(first) = asked.join_next().await {
        let (mut found, mut failure) = (Vec::new(), None);
        for answer in std::iter::once(first).chain(std::iter::from_fn(|| asked.try_join_next())) {
            let (sought, works) = answer.map_err(broken_off)?;
            let works: Vec<Known<Work>> = match works {
                Ok(works) => works.into_iter().map(Known::new).collect(),
                Err(e) => {
                    failure = Some(e);
                    continue;
                }
            };
            let reference = &mut bibliography[sought.at];
            reference.is_searched = true;
            let same = || retitled(reference.parsed.as_ref()?, &sought.near);
            if let Some(work) = named(&sought.entry, &works).or_else(same).cloned() {
                cite(reference, &work);
                found.push(work);
            }
        }
        openalex.cache(&found).await?;
        openalex.keep_found(paper_key, bibliography).await?;
        if let Some(failure) = failure {
            return Err(failure);
        }
    }
    Ok(())
}

/// Cites what the free search finds, and gives the entries that are left.
async fn search_near(
    openalex: &OpenAlex<'_>,
    paper_key: &str,
    bibliography: &mut [Reference],
    open: Vec<Sought>,
) -> Result<Vec<Sought>, CoreError> {
    let mut left = Vec::new();
    let mut asked = JoinSet::new();
    for sought in open {
        let core = openalex.core.clone();
        match bibliography[sought.at].parsed.clone() {
            Some(parsed) => {
                asked.spawn(async move { (sought, works_near(&core.openalex(), &parsed).await) });
            }
            None => left.push(sought),
        }
    }
    let mut waiting: Vec<(Sought, Vec<String>)> = Vec::new();
    while let Some(answer) = asked.join_next().await {
        let (sought, ids) = answer.map_err(broken_off)?;
        waiting.push((sought, ids?));
        let ids: BTreeSet<&String> = waiting.iter().flat_map(|(_, ids)| ids).collect();
        // One request holds this many ids, and one more entry can bring ten.
        if ids.len() + MOST_COMPLETIONS <= MAX_OR_VALUES_PER_FILTER && !asked.is_empty() {
            continue;
        }
        let ids: Vec<String> = ids.into_iter().cloned().collect();
        let works = match ids.is_empty() {
            true => Vec::new(),
            false => openalex.candidates(&ids).await?,
        };
        let mut found = Vec::new();
        for (mut sought, ids) in waiting.drain(..) {
            let own = works
                .iter()
                .filter(|w| ids.iter().any(|id| id == w.openalex_id()));
            sought.near = own.cloned().map(Known::new).collect();
            match named(&sought.entry, &sought.near).cloned() {
                Some(work) => {
                    let reference = &mut bibliography[sought.at];
                    cite(reference, &work);
                    reference.is_searched = true;
                    found.push(work);
                }
                None => left.push(sought),
            }
        }
        openalex.cache(&found).await?;
        openalex.keep_found(paper_key, bibliography).await?;
    }
    Ok(left)
}
