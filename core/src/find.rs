//! Finding a text, letter for letter, in the papers of the library.

use crate::error::CoreError;
use crate::extraction::entries::{joined, Words};
use crate::facade::Core;
use crate::geometry::{union_bounds, Bounds};
use crate::ocr;
use crate::pdf::text::{printed_glyphs, printed_lines, Direction, TextLine};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

/// Raised when the text of a page is read differently, so that what is kept is read again.
const READER: i64 = 1;
/// How many matches of a paper [`Find::in_library`] shows.
const SHOWN: usize = 3;

/// A place in a page: printed line, then character.
type Place = (usize, usize);

/// Where a text stands in the printed lines of a page, both ends included.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub first: Place,
    pub last: Place,
}

/// Ligatures and styled letters become plain ones, capitals small ones.
fn plain(c: char, mut each: impl FnMut(char)) {
    if c.is_ascii() {
        each(c.to_ascii_lowercase());
    } else {
        std::iter::once(c)
            .nfkc()
            .flat_map(char::to_lowercase)
            .for_each(each);
    }
}

/// A text to look for.
#[derive(Debug, Clone)]
pub struct Needle(String);

impl Needle {
    /// None when there is nothing in the text but spaces.
    pub fn new(text: &str) -> Option<Needle> {
        let mut folded = String::new();
        text.nfkc().for_each(|c| plain(c, |c| folded.push(c)));
        let words: Vec<&str> = folded.split_whitespace().collect();
        (!words.is_empty()).then(|| Needle(words.join(" ")))
    }

    /// Where the text stands in the printed lines of a page, in their order. A match can run over
    /// the end of a line, and over the hyphen of a word broken there.
    pub fn find_in<S: AsRef<str>>(&self, lines: &[S]) -> Vec<Span> {
        let mut found: BTreeMap<Place, Place> = BTreeMap::new();
        // With the hyphens left in, only a text that has one can stand anywhere else.
        let ways: &[bool] = match self.0.contains('-') {
            true => &[true, false],
            false => &[true],
        };
        for &joined in ways {
            let page = FlatPage::of(lines, joined);
            let (mut first_line, mut last_line) = (0, 0);
            for start in self.starts_in(&page.text) {
                let last = start + self.0.len() - 1;
                found.insert(
                    page.place(start, &mut first_line),
                    page.place(last, &mut last_line),
                );
            }
        }
        let mut spans: Vec<Span> = Vec::new();
        for (first, last) in found {
            if spans.last().is_none_or(|before| before.last < first) {
                spans.push(Span { first, last });
            }
        }
        spans
    }

    /// Every place in a text, also those that overlap.
    fn starts_in(&self, text: &str) -> Vec<usize> {
        let first = self.0.chars().next().map_or(1, char::len_utf8);
        let mut starts = Vec::new();
        let mut from = 0;
        while let Some(at) = text[from..].find(&self.0) {
            starts.push(from + at);
            from += at + first;
        }
        starts
    }
}

/// A page as one line, all letters plain and small, with single spaces.
struct FlatPage {
    text: String,
    lines: Vec<FlatLine>,
}

struct FlatLine {
    /// Where it begins in the text of the page.
    start: usize,
    /// The character that each of its bytes comes from. None when that is the byte of the same
    /// number, as in most lines.
    origins: Option<Vec<usize>>,
}

impl FlatPage {
    /// `joined` takes a hyphen at the end of a line as the break of a word, otherwise it is part of
    /// the text.
    fn of<S: AsRef<str>>(lines: &[S], joined: bool) -> FlatPage {
        let length = lines.iter().map(|line| line.as_ref().len() + 1).sum();
        let mut page = FlatPage {
            text: String::with_capacity(length),
            lines: Vec::with_capacity(lines.len()),
        };
        for line in lines {
            let line = line.as_ref().trim_end();
            let broken = line.strip_suffix('-');
            page.push(broken.filter(|_| joined).unwrap_or(line), broken.is_none());
        }
        page
    }

    fn push(&mut self, line: &str, has_space_after: bool) {
        let start = self.text.len();
        let mut is_after_space = self.text.is_empty() || self.text.ends_with(' ');
        if is_flat(line) && !(is_after_space && (line.is_empty() || line.starts_with(' '))) {
            self.text.push_str(line);
            self.text[start..].make_ascii_lowercase();
            if has_space_after {
                self.text.push(' ');
            }
            let origins = None;
            return self.lines.push(FlatLine { start, origins });
        }
        let mut origins = Vec::with_capacity(line.len() + 1);
        let mut push = |c: char, origin: usize| {
            let is_space = c.is_whitespace();
            if !(is_space && is_after_space) {
                let c = if is_space { ' ' } else { c };
                self.text.push(c);
                origins.resize(origins.len() + c.len_utf8(), origin);
            }
            is_after_space = is_space;
        };
        let mut end = 0;
        for (i, c) in line.chars().enumerate() {
            plain(c, |c| push(c, i));
            end = i + 1;
        }
        if has_space_after {
            push(' ', end);
        }
        let origins = Some(origins);
        self.lines.push(FlatLine { start, origins });
    }

    /// Where a byte of the text comes from. It is looked for from `line` on, which is left at the
    /// line it was found in.
    fn place(&self, at: usize, line: &mut usize) -> Place {
        while self
            .lines
            .get(*line + 1)
            .is_some_and(|next| next.start <= at)
        {
            *line += 1;
        }
        let FlatLine { start, origins } = &self.lines[*line];
        let byte = at - start;
        (
            *line,
            origins.as_ref().map_or(byte, |origins| origins[byte]),
        )
    }
}

/// Whether only capitals keep a line from being the same when it is flat.
fn is_flat(line: &str) -> bool {
    let bytes = line.as_bytes();
    let has_control = bytes
        .iter()
        .fold(false, |found, byte| found | (*byte < b' '));
    let pairs = bytes.iter().zip(bytes.iter().skip(1));
    let has_spaces = pairs.fold(false, |found, (a, b)| found | (*a == b' ') & (*b == b' '));
    line.is_ascii() && !has_control && !has_spaces
}

/// A match with the text of its line, of the line before and of the line after around it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Excerpt {
    pub page: i32,
    pub before: String,
    #[serde(rename = "match")]
    pub matched: String,
    pub after: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaperMatches {
    pub paper_key: String,
    pub title: Option<String>,
    pub count: usize,
    /// The first ones, in the order of the paper.
    pub first: Vec<Excerpt>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryMatches {
    /// Those with the most matches first.
    pub papers: Vec<PaperMatches>,
    /// How many papers were not looked through, as [`Find::read_texts`] has not read them.
    pub unread: usize,
}

impl Excerpt {
    fn whole(&self) -> String {
        [self.before.as_str(), &self.matched, &self.after].concat()
    }
}

fn excerpt(page: i32, lines: &[&str], span: Span) -> Excerpt {
    let ((first, from), (last, to)) = (span.first, span.last);
    let part = |line: usize, from: usize, to: usize| -> String {
        let characters = lines[line].chars();
        characters
            .skip(from)
            .take(to.saturating_sub(from))
            .collect()
    };
    let end = |line: usize| lines[line].chars().count();
    let join = |parts: Vec<String>| {
        let mut out = String::new();
        for part in parts {
            if !out.is_empty() && !out.ends_with(['-', ' ']) {
                out.push(' ');
            }
            out.push_str(&part);
        }
        out
    };
    let goes_on = |text: &str| text.is_empty() || text.ends_with(['-', ' ']);
    let mut before = Vec::new();
    if first > 0 {
        before.push(lines[first - 1].trim().to_owned());
    }
    before.push(part(first, 0, from));
    let mut before = join(before);
    if from == 0 && !goes_on(&before) {
        before.push(' ');
    }
    let matched: Vec<String> = (first..=last)
        .map(|line| {
            let from = if line == first { from } else { 0 };
            let to = if line == last { to + 1 } else { end(line) };
            part(line, from, to)
        })
        .collect();
    let matched = join(matched);
    let mut after = vec![part(last, to + 1, end(last))];
    if after[0].is_empty() && !goes_on(&matched) {
        after[0].push(' ');
    }
    if last + 1 < lines.len() {
        after.push(lines[last + 1].trim().to_owned());
    }
    Excerpt {
        page,
        before,
        matched,
        after: join(after),
    }
}

/// The words of a paper as far as [`mend`] asks for them in some excerpts.
fn words_for(excerpts: &[Excerpt], pages: &[String]) -> Words {
    // Whatever a word is looked for as, it has the letters after the hyphen.
    let ends: HashSet<String> = excerpts
        .iter()
        .flat_map(|e| {
            let whole = e.whole();
            let rests = whole.split('-').skip(1);
            let ends = rests.map(|rest| rest.split(|c: char| !c.is_alphabetic()).next());
            let ends = ends.map(|end| end.unwrap_or_default().to_lowercase());
            ends.collect::<Vec<String>>()
        })
        .filter(|end| !end.is_empty())
        .collect();
    if ends.is_empty() {
        return Words::of_lines(std::iter::empty());
    }
    let lines = pages.iter().flat_map(|page| page.split('\n'));
    let mut small = String::new();
    Words::of_lines(lines.filter(|line| {
        if line.is_ascii() {
            // Many times faster than `to_lowercase`, and this goes over the whole paper.
            small.clear();
            small.push_str(line);
            small.make_ascii_lowercase();
        } else {
            small = line.to_lowercase();
        }
        ends.iter().any(|end| small.contains(end))
    }))
}

/// Puts words together again that a line break in the excerpts divided, as far as the paper has
/// them whole elsewhere.
fn mend(words: &Words, excerpts: &mut [Excerpt]) {
    // Several matches in a line have the same text around them.
    let (mut last, mut broken) = (String::new(), Vec::new());
    for excerpt in excerpts {
        let whole = excerpt.whole();
        if whole != last {
            broken = words.breaks(&whole);
            last = whole;
        }
        if broken.is_empty() {
            continue;
        }
        let mut start = 0;
        for part in [
            &mut excerpt.before,
            &mut excerpt.matched,
            &mut excerpt.after,
        ] {
            let end = start + part.len();
            let inside = broken.iter().filter(|at| (start..end).contains(at));
            for at in inside.rev() {
                part.remove(at - start);
            }
            start = end;
        }
    }
}

/// How often a text stands in the kept pages of a paper, and the first places.
fn search(needle: &Needle, pages: &str) -> Result<(usize, Vec<Excerpt>), CoreError> {
    let pages: Vec<String> = serde_json::from_str(pages)?;
    let (mut count, mut first) = (0, Vec::new());
    for (number, page) in (1..).zip(&pages) {
        let lines: Vec<&str> = page.split('\n').collect();
        let spans = needle.find_in(&lines);
        count += spans.len();
        let left = SHOWN - first.len();
        let shown = spans.into_iter().take(left);
        first.extend(shown.map(|span| excerpt(number, &lines, span)));
    }
    mend(&words_for(&first, &pages), &mut first);
    Ok((count, first))
}

fn boxes(printed: &[Vec<Bounds>], span: Span) -> Vec<Bounds> {
    (span.first.0..=span.last.0)
        .filter_map(|line| {
            let glyphs = printed.get(line)?;
            let from = if line == span.first.0 {
                span.first.1
            } else {
                0
            };
            let to = if line == span.last.0 {
                (span.last.1 + 1).min(glyphs.len())
            } else {
                glyphs.len()
            };
            let drawn: Vec<Bounds> = glyphs
                .get(from..to)?
                .iter()
                .copied()
                .filter(|b| b.w > 0.0 && b.h > 0.0)
                .collect();
            union_bounds(&drawn)
        })
        .collect()
}

/// The boxes of the characters of each printed line of a page.
type PageBoxes = Arc<Vec<Vec<Bounds>>>;

/// The paper that was searched last, by the file it is from.
#[derive(Default)]
pub(crate) struct SearchedPaper {
    file: String,
    /// Of each page.
    text: Option<Arc<Vec<String>>>,
    pages: HashMap<i32, PageBoxes>,
}

impl SearchedPaper {
    /// Forgets what is from another file.
    fn turn_to(&mut self, file: &str) -> &mut SearchedPaper {
        if self.file != file {
            *self = SearchedPaper {
                file: file.to_owned(),
                ..Default::default()
            };
        }
        self
    }
}

/// The text of a page as the search keeps it, a printed line in each line.
pub(crate) fn page_text(lines: &[TextLine]) -> String {
    printed_lines(lines).join("\n")
}

pub struct Find<'a> {
    core: &'a Core,
}

impl Core {
    pub fn find(&self) -> Find<'_> {
        Find { core: self }
    }
}

/// A paper whose PDF is here or in Notion, the file its text is kept under, and its title.
struct Held {
    paper_key: String,
    file: String,
    title: Option<String>,
}

impl Find<'_> {
    async fn held(&self) -> Result<Vec<Held>, CoreError> {
        let library = self.core.library()?;
        let rows = sqlx::query("SELECT paper_key, sha256, identity_title FROM local_papers")
            .fetch_all(library.store.pool())
            .await?;
        let mut known = HashMap::new();
        for row in rows {
            let key: String = row.try_get("paper_key")?;
            let file: Option<String> = row.try_get("sha256")?;
            known.insert(key, (file, row.try_get("identity_title")?));
        }
        let away = self
            .core
            .notion()
            .away()
            .await?
            .into_iter()
            .map(|(key, _)| key);
        let keys = library.layout.held_keys()?.into_iter().chain(away);
        Ok(keys
            .map(|paper_key| {
                let (file, title) = known.remove(&paper_key).unwrap_or_default();
                Held {
                    file: file.unwrap_or_else(|| paper_key.clone()),
                    title,
                    paper_key,
                }
            })
            .collect())
    }

    /// The kept text of each page, as JSON.
    async fn kept(&self, file: &str) -> Result<Option<String>, CoreError> {
        let library = self.core.library()?;
        Ok(
            sqlx::query_scalar("SELECT pages FROM texts WHERE file = ? AND reader = ?")
                .bind(file)
                .bind(READER)
                .fetch_optional(library.store.pool())
                .await?,
        )
    }

    /// Reads a paper page by page, so that the screen can draw in between.
    async fn read(&self, paper_key: &str) -> Result<Vec<String>, CoreError> {
        let mut pages = Vec::new();
        for page in 1..=self.core.pdf().page_count(paper_key).await? {
            let lines = self.core.pdf().text_lines(paper_key, page).await?;
            pages.push(page_text(&lines));
        }
        Ok(pages)
    }

    /// The file the text of a held paper is kept under.
    pub(crate) async fn file_of(&self, paper_key: &str) -> Result<String, CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.read().await;
        let paper_key = keys.now(paper_key);
        library.layout.require_held(paper_key)?;
        let file: Option<Option<String>> =
            sqlx::query_scalar("SELECT sha256 FROM local_papers WHERE paper_key = ?")
                .bind(paper_key)
                .fetch_optional(library.store.pool())
                .await?;
        Ok(file.flatten().unwrap_or_else(|| paper_key.to_owned()))
    }

    pub(crate) async fn keep(&self, file: &str, mut pages: Vec<String>) -> Result<(), CoreError> {
        let mut tx = self.core.library()?.store.begin().await?;
        ocr::fill_in(&mut tx, file, &mut pages).await?;
        let before: Option<String> = sqlx::query_scalar("SELECT pages FROM texts WHERE file = ?")
            .bind(file)
            .fetch_optional(&mut *tx)
            .await?;
        let before: Vec<String> = before
            .map(|before| serde_json::from_str(&before))
            .transpose()?
            .unwrap_or_default();
        let same: Vec<usize> = (1..)
            .zip(before.iter().zip(&pages))
            .filter(|(_, (before, now))| before == now)
            .map(|(page, _)| page)
            .collect();
        sqlx::query("INSERT OR REPLACE INTO texts (file, reader, pages) VALUES (?, ?, ?)")
            .bind(file)
            .bind(READER)
            .bind(serde_json::to_string(&pages)?)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "DELETE FROM meanings WHERE file = ? \
             AND page NOT IN (SELECT value FROM json_each(?))",
        )
        .bind(file)
        .bind(serde_json::to_string(&same)?)
        .execute(&mut *tx)
        .await?;
        Ok(tx.commit().await?)
    }

    /// The file, the key and the title of each held paper.
    pub(crate) async fn held_files(
        &self,
        is_in_project: bool,
    ) -> Result<Vec<(String, String, Option<String>)>, CoreError> {
        let held = match is_in_project {
            true => self.held_in_projects().await?,
            false => self.held().await?,
        };
        Ok(held
            .into_iter()
            .map(|h| (h.file, h.paper_key, h.title))
            .collect())
    }

    /// The boxes of printed lines of a page, both ends included.
    pub(crate) async fn bounds_of_lines(
        &self,
        paper_key: &str,
        page: i32,
        (first, last): (usize, usize),
    ) -> Result<Vec<Bounds>, CoreError> {
        let file = self.file_of(paper_key).await?;
        let printed = self.boxes_of(paper_key, &file, page).await?;
        let to_end = printed.get(last).map_or(0, |line| line.len());
        Ok(boxes(
            &printed,
            Span {
                first: (first, 0),
                last: (last, to_end),
            },
        ))
    }

    /// The text of each page of a held paper, a printed line in each line.
    pub async fn pages(&self, paper_key: &str) -> Result<Vec<String>, CoreError> {
        match self.kept_pages(paper_key).await? {
            Some(pages) => Ok(pages),
            None => self.read(paper_key).await,
        }
    }

    /// The text that is kept of a held paper, which changes when a page is read or corrected. `None`
    /// for one that is not read yet.
    pub async fn kept_pages(&self, paper_key: &str) -> Result<Option<Vec<String>>, CoreError> {
        self.kept_of(&self.file_of(paper_key).await?).await
    }

    /// The same by its file, which need not be on this computer.
    pub(crate) async fn kept_of(&self, file: &str) -> Result<Option<Vec<String>>, CoreError> {
        let kept = self.kept(file).await?;
        Ok(kept.map(|kept| serde_json::from_str(&kept)).transpose()?)
    }

    /// Reads and keeps the text of every held paper that is not read yet, and forgets the text of
    /// files that are gone. Papers that cannot be read stay unread. Gives how many are.
    pub async fn read_texts(&self) -> Result<usize, CoreError> {
        let _one_at_a_time = self.core.reading().lock().await;
        let library = self.core.library()?;
        let held = self.held().await?;
        let files: Vec<&String> = held.iter().map(|held| &held.file).collect();
        for forget in [
            "DELETE FROM texts WHERE file NOT IN (SELECT value FROM json_each(?))",
            "DELETE FROM ocr_pages WHERE file NOT IN (SELECT value FROM json_each(?))",
            "DELETE FROM formulas WHERE file NOT IN (SELECT value FROM json_each(?))",
            "DELETE FROM meanings WHERE file NOT IN (SELECT value FROM json_each(?))",
        ] {
            sqlx::query(forget)
                .bind(serde_json::to_string(&files)?)
                .execute(library.store.pool())
                .await?;
        }
        let kept: Vec<String> = sqlx::query_scalar("SELECT file FROM texts WHERE reader = ?")
            .bind(READER)
            .fetch_all(library.store.pool())
            .await?;
        let mut kept: HashSet<String> = kept.into_iter().collect();
        let mut unread = 0;
        for paper in &held {
            if kept.contains(&paper.file) {
                continue;
            }
            if self.core.is_unfinished(&paper.paper_key).await? {
                unread += 1;
                continue;
            }
            // Keeps the text too, and a paper that is being opened is read once for both.
            let _ = self.core.extraction().view(&paper.paper_key).await;
            if self.kept(&paper.file).await?.is_none() {
                let Ok(pages) = self.read(&paper.paper_key).await else {
                    unread += 1;
                    continue;
                };
                self.keep(&paper.file, pages).await?;
            }
            kept.insert(paper.file.clone());
        }
        Ok(unread)
    }

    /// Printed lines of a paper as running text. A word broken at the end of a line is put together
    /// as far as the paper has it whole elsewhere.
    pub async fn running_text(
        &self,
        paper_key: &str,
        lines: Vec<String>,
    ) -> Result<String, CoreError> {
        let mut text = joined(lines.into_iter());
        let held = self.held().await?.into_iter();
        let Some(paper) = held.into_iter().find(|held| held.paper_key == paper_key) else {
            return Ok(text);
        };
        if let Some(pages) = self.kept(&paper.file).await? {
            let pages: Vec<String> = serde_json::from_str(&pages)?;
            let lines = pages.iter().flat_map(|page| page.split('\n'));
            for at in Words::of_lines(lines).breaks(&text).into_iter().rev() {
                text.remove(at);
            }
        }
        Ok(text)
    }

    /// How often a text stands on each page of a held paper, without reading where, which takes far
    /// longer. Case and line breaks do not matter. Empty for a text without a letter. Fails
    /// with `NoText` when no page of the paper has one, as in a scan.
    pub async fn counts(&self, paper_key: &str, text: &str) -> Result<Vec<usize>, CoreError> {
        let Some(needle) = Needle::new(text) else {
            return Ok(Vec::new());
        };
        let file = self.file_of(paper_key).await?;
        let pages = self.text(paper_key, &file).await?;
        if pages.iter().all(|page| page.trim().is_empty()) {
            return Err(CoreError::NoText(paper_key.to_owned()));
        }
        let count = |page: &String| needle.find_in(&page.split('\n').collect::<Vec<_>>()).len();
        Ok(pages.iter().map(count).collect())
    }

    /// The boxes of each match on a page, one for each printed line it stands in.
    pub async fn on_page(
        &self,
        paper_key: &str,
        text: &str,
        page: i32,
    ) -> Result<Vec<Vec<Bounds>>, CoreError> {
        let file = self.file_of(paper_key).await?;
        let spans = self.spans(paper_key, &file, text, page).await?;
        if spans.is_empty() {
            return Ok(Vec::new());
        }
        let printed = self.boxes_of(paper_key, &file, page).await?;
        Ok(spans
            .into_iter()
            .map(|span| boxes(&printed, span))
            .collect())
    }

    /// The quads of a text highlight over each match on a page, as high as the lines are.
    pub async fn quads_on_page(
        &self,
        paper_key: &str,
        text: &str,
        page: i32,
    ) -> Result<Vec<Vec<Bounds>>, CoreError> {
        let file = self.file_of(paper_key).await?;
        let spans = self.spans(paper_key, &file, text, page).await?;
        let mut lines = self.core.pdf().text_lines(paper_key, page).await?;
        for line in &mut lines {
            let Bounds { x, y, w, h } = line.bounds;
            for glyph in &mut line.glyphs {
                glyph.bounds = match line.direction {
                    Direction::Right | Direction::Left => Bounds {
                        y,
                        h,
                        ..glyph.bounds
                    },
                    Direction::Down | Direction::Up => Bounds {
                        x,
                        w,
                        ..glyph.bounds
                    },
                };
            }
        }
        let printed: Vec<Vec<Bounds>> = printed_glyphs(&lines)
            .into_iter()
            .map(|line| line.iter().map(|glyph| glyph.bounds).collect())
            .collect();
        Ok(spans
            .into_iter()
            .map(|span| boxes(&printed, span))
            .collect())
    }

    async fn spans(
        &self,
        paper_key: &str,
        file: &str,
        text: &str,
        page: i32,
    ) -> Result<Vec<Span>, CoreError> {
        let Some(needle) = Needle::new(text) else {
            return Ok(Vec::new());
        };
        let pages = self.text(paper_key, file).await?;
        let index = usize::try_from(page - 1).ok();
        let text = index.and_then(|index| pages.get(index)).ok_or_else(|| {
            CoreError::InvalidInput(format!(
                "page {page} is not one of the {} pages",
                pages.len()
            ))
        })?;
        Ok(needle.find_in(&text.split('\n').collect::<Vec<_>>()))
    }

    /// The text of a paper, which stays in memory as a search is typed letter by letter.
    async fn text(&self, paper_key: &str, file: &str) -> Result<Arc<Vec<String>>, CoreError> {
        if let Some(text) = &self.core.searched().turn_to(file).text {
            return Ok(text.clone());
        }
        let text = Arc::new(self.pages(paper_key).await?);
        let mut searched = self.core.searched();
        if searched.file == file {
            searched.text = Some(text.clone());
        }
        Ok(text)
    }

    /// Forgets the text of a file that stays in memory, as another page of it was read.
    pub(crate) fn renew(&self, file: &str) {
        let mut searched = self.core.searched();
        if searched.file == file {
            *searched = SearchedPaper::default();
        }
    }

    /// Reads what a search in a paper needs, so that the first one does not wait for it.
    pub async fn prepare(&self, paper_key: &str) -> Result<(), CoreError> {
        let file = self.file_of(paper_key).await?;
        self.text(paper_key, &file).await?;
        Ok(())
    }

    /// The boxes of a page, which stay in memory as well.
    async fn boxes_of(
        &self,
        paper_key: &str,
        file: &str,
        page: i32,
    ) -> Result<PageBoxes, CoreError> {
        {
            let searched = self.core.searched();
            let known = searched.pages.get(&page).filter(|_| searched.file == file);
            if let Some(boxes) = known {
                return Ok(boxes.clone());
            }
        }
        let lines = self.core.pdf().text_lines(paper_key, page).await?;
        let printed = printed_glyphs(&lines).into_iter();
        let boxes = printed.map(|line| line.iter().map(|g| g.bounds).collect());
        let boxes: PageBoxes = Arc::new(boxes.collect());
        let mut searched = self.core.searched();
        if searched.file == file {
            searched.pages.insert(page, boxes.clone());
        }
        Ok(boxes)
    }

    /// Those that the user has made a project of, not the ones opened from its references.
    async fn held_in_projects(&self) -> Result<Vec<Held>, CoreError> {
        let roots: HashSet<String> = sqlx::query_scalar("SELECT root_paper_key FROM projects")
            .fetch_all(self.core.library()?.store.pool())
            .await?
            .into_iter()
            .collect();
        let mut held = self.held().await?;
        held.retain(|paper| roots.contains(&paper.paper_key));
        Ok(held)
    }

    /// The papers of the projects a text stands in, as far as [`Self::read_texts`] has read them.
    pub async fn in_library(&self, text: &str) -> Result<LibraryMatches, CoreError> {
        let Some(needle) = Needle::new(text) else {
            return Ok(LibraryMatches::default());
        };
        let failed =
            |e: tokio::task::JoinError| CoreError::Store(format!("the search failed: {e}"));
        let held = Arc::new(self.held_in_projects().await?);
        let next = Arc::new(AtomicUsize::new(0));
        let at_once = std::thread::available_parallelism().map_or(1, usize::from);
        // Each takes the next paper as soon as it is done with one, as some are far longer.
        let searches = (0..at_once).map(|_| {
            let (core, needle) = (self.core.clone(), needle.clone());
            let (held, next) = (held.clone(), next.clone());
            tokio::spawn(async move {
                let mut searched = Vec::new();
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(paper) = held.get(at) else {
                        return Ok::<_, CoreError>(searched);
                    };
                    let Some(pages) = core.find().kept(&paper.file).await? else {
                        searched.push((at, None));
                        continue;
                    };
                    let needle = needle.clone();
                    let search = tokio::task::spawn_blocking(move || search(&needle, &pages));
                    searched.push((at, Some(search.await.map_err(failed)??)));
                }
            })
        });
        let mut searched = Vec::with_capacity(held.len());
        for search in searches.collect::<Vec<_>>() {
            searched.extend(search.await.map_err(failed)??);
        }
        searched.sort_by_key(|(at, _)| *at);
        let mut out = LibraryMatches::default();
        for (at, found) in searched {
            match found {
                None => out.unread += 1,
                Some((0, _)) => {}
                Some((count, first)) => out.papers.push(PaperMatches {
                    paper_key: held[at].paper_key.clone(),
                    title: held[at].title.clone(),
                    count,
                    first,
                }),
            }
        }
        out.papers
            .sort_by_key(|paper| std::cmp::Reverse(paper.count));
        Ok(out)
    }
}
