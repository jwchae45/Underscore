//! Where the entries of a bibliography start in a document that does not name them.

use super::entries::{body_lines, joined, text_of, Body, HEIGHT_SLACK_PT};
use super::style;
use crate::error::CoreError;
use crate::geometry::{same_text_line, Bounds};
use crate::openalex::resolver::squashed;
use crate::pdf::text::{Direction, TextLine, TextPages};
use std::collections::BTreeMap;
use std::rc::Rc;

/// Page, then line.
pub(super) type At = (i32, usize);

pub(super) struct List<'d> {
    /// From the first page with a heading on, the same for all lists.
    pub pages: Rc<Body<'d>>,
    pub starts: Vec<At>,
    pub end: At,
    /// Of each entry.
    texts: Vec<String>,
}

impl List<'_> {
    /// The lines from the first entry to the end of the last one, and their pages.
    pub(super) fn lines(&self) -> impl Iterator<Item = (i32, &TextLine)> {
        let pages = self.pages.range(self.starts[0].0..=self.end.0);
        pages.flat_map(|(page, lines)| {
            let own = lines.iter().enumerate();
            own.filter(|(i, _)| self.starts[0] <= (*page, *i) && (*page, *i) < self.end)
                .map(|(_, line)| (*page, *line))
        })
    }

    /// Whether the entries have their numbers printed.
    pub(super) fn is_labelled(&self) -> bool {
        self.texts.iter().all(|text| label(text).is_some())
    }

    /// The number and the title of each entry, no title when it is not in the style of the list.
    pub(super) fn titles(&self) -> Vec<(Option<u32>, Option<String>)> {
        let style = style::style_of(self.texts.iter().map(String::as_str));
        let title = |text: &String| style?.read(text, None).map(|parsed| parsed.title);
        self.texts
            .iter()
            .map(|text| (label(text), title(text)))
            .collect()
    }
}

/// A printed line, of which an accent or a raised piece can be a text line of its own.
struct Row {
    at: At,
    bounds: Bounds,
    text: String,
    /// Which run of rows below each other it is in.
    column: usize,
}

fn is_heading(line: &TextLine) -> bool {
    let text = text_of(line);
    let title = text.trim_start_matches(|c: char| !c.is_alphabetic());
    title
        .chars()
        .all(|c| c.is_alphabetic() || c.is_whitespace())
        && ["references", "bibliography"].contains(&squashed(title).as_str())
}

/// The rows between a heading and the next one that says the same, or the end of the document.
fn rows_after(pages: &Body<'_>, heading: At) -> (Vec<Row>, Option<At>) {
    let mut rows: Vec<Row> = Vec::new();
    for (page, lines) in pages.range(heading.0..) {
        for (i, line) in lines.iter().enumerate() {
            let at = (*page, i);
            if at > heading && is_heading(line) {
                return (rows, Some(at));
            }
            let text = text_of(line);
            let is_printed = line.bounds.h > 0.0
                && line.direction == Direction::Right
                && !text.trim().is_empty();
            if at <= heading || !is_printed {
                continue;
            }
            let mut column = 0;
            if let Some(open) = rows.last_mut() {
                let is_below = open.at.0 == *page && open.bounds.y < line.bounds.center().y;
                if open.at.0 == *page && same_text_line(&open.bounds, &line.bounds) {
                    open.text.push_str(&text);
                    continue;
                }
                column = open.column + usize::from(!is_below);
            }
            rows.push(Row {
                at,
                bounds: line.bounds,
                text,
                column,
            });
        }
    }
    (rows, None)
}

/// The number an entry starts with, as in "[12] ", "(12) " or "12. ".
pub(super) fn label(text: &str) -> Option<u32> {
    let text = text.trim_start();
    let (number, _) = match (text.strip_prefix('['), text.strip_prefix('(')) {
        (Some(rest), _) => rest.split_once(']')?,
        (_, Some(rest)) => rest.split_once(") ")?,
        _ => text.split_once(". ")?,
    };
    let is_number = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    is_number.then(|| number.parse().ok()).flatten()
}

/// The rows with the next number each.
fn labelled(rows: &[Row]) -> Vec<usize> {
    let mut starts: Vec<usize> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if label(&row.text) == Some(starts.len() as u32 + 1) {
            starts.push(i);
        } else if starts.is_empty() {
            break;
        }
    }
    starts
}

/// The rows at the left edge of their column, when others are indented.
fn hanging(rows: &[Row]) -> Vec<usize> {
    let mut left: BTreeMap<usize, f64> = BTreeMap::new();
    for row in rows {
        let edge = left.entry(row.column).or_insert(row.bounds.x);
        *edge = edge.min(row.bounds.x);
    }
    (0..rows.len())
        .filter(|i| rows[*i].bounds.x - left[&rows[*i].column] < rows[*i].bounds.h / 2.0)
        .collect()
}

/// What most of some lengths agree on.
fn usual(lengths: &[f64]) -> Option<f64> {
    let mut sorted = lengths.to_vec();
    sorted.sort_by(f64::total_cmp);
    let agreeing = |own: f64| {
        let shorter = sorted.partition_point(|other| other - own < -HEIGHT_SLACK_PT);
        sorted.partition_point(|other| other - own <= HEIGHT_SLACK_PT) - shorter
    };
    lengths.iter().copied().max_by_key(|own| agreeing(*own))
}

/// How far a row is below the one before it in its column.
fn drop_of(rows: &[Row], i: usize) -> Option<f64> {
    let before = &rows[i.checked_sub(1)?];
    (before.column == rows[i].column).then(|| rows[i].bounds.y - before.bounds.y)
}

fn usual_drop(rows: &[Row]) -> Option<f64> {
    let drops: Vec<f64> = (0..rows.len()).filter_map(|i| drop_of(rows, i)).collect();
    usual(&drops)
}

/// The rows after a gap, and those at the top of a column.
fn spaced(rows: &[Row]) -> Vec<usize> {
    // What follows the list can be set in another way.
    let near = rows.partition_point(|row| row.at.0 <= rows[0].at.0 + 1);
    let Some(usual) = usual_drop(&rows[..near]) else {
        return Vec::new();
    };
    (0..rows.len())
        .filter(|i| drop_of(rows, *i).is_none_or(|drop| drop > usual + HEIGHT_SLACK_PT))
        .collect()
}

fn text_between(rows: &[Row], from: usize, to: usize) -> String {
    joined(rows[from..to].iter().map(|row| row.text.clone()))
}

fn texts(rows: &[Row], starts: &[usize]) -> Vec<String> {
    let ends = starts.iter().skip(1).copied().chain([rows.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(from, to)| text_between(rows, *from, to))
        .collect()
}

/// The entries that start at some rows, up to the last one in the style of the list, as the rows
/// they start at and the row after them. None when most of them are not in one style.
fn entries_of(rows: &[Row], starts: Vec<usize>) -> Option<(Vec<usize>, usize)> {
    let (starts, end, is_in_style) = cut(rows, starts)?;
    is_in_style.then_some((starts, end))
}

/// Those entries, and whether most of them are in one style.
fn cut(rows: &[Row], mut starts: Vec<usize>) -> Option<(Vec<usize>, usize, bool)> {
    let is_labelled = starts
        .first()
        .is_some_and(|i| label(&rows[*i].text).is_some());
    let height = rows.first()?.bounds.h;
    let own = texts(rows, &starts);
    let (_, style) = style::best_of(own.iter().map(String::as_str));
    let reads = |text: &str| style.fits(text);
    if !is_labelled {
        // The next heading is taller than the entries.
        let is_next_heading =
            |i: usize| rows[starts[i]].bounds.h > height + HEIGHT_SLACK_PT && !reads(&own[i]);
        let end = (0..starts.len()).find(|i| is_next_heading(*i));
        starts.truncate(end.unwrap_or(starts.len()));
        while starts.last().is_some() && !reads(&own[starts.len() - 1]) {
            starts.pop();
        }
    }
    let last = *starts.last()?;
    let drop = usual_drop(&rows[..=last])?;
    let at_edge = hanging(rows);
    let goes_on = |i: &usize| {
        let is_near = match drop_of(rows, *i) {
            Some(own) => own <= drop + HEIGHT_SLACK_PT,
            None => !at_edge.contains(i),
        };
        is_near && rows[*i].bounds.h <= height + HEIGHT_SLACK_PT
    };
    let end_after = |i: usize| i + 1 + (i + 1..rows.len()).take_while(goes_on).count();
    let mut end = end_after(last);
    // The rest of the last entry can be all there is in the next column.
    if end < rows.len() && !reads(&text_between(rows, last, end)) {
        let longer = end_after(end);
        if reads(&text_between(rows, last, longer)) {
            end = longer;
        }
    }
    let fitting = texts(&rows[..end], &starts)
        .iter()
        .filter(|t| reads(t))
        .count();
    let is_in_style = fitting * 2 > starts.len();
    Some((starts, end, is_in_style))
}

/// An entry can go on at the top of a column. It ends before when both parts are entries.
fn without_carried(rows: &[Row], starts: Vec<usize>) -> Vec<usize> {
    let own = texts(rows, &starts);
    let (_, style) = style::best_of(own.iter().map(String::as_str));
    let is_top = |i: usize| i > 0 && rows[i].column != rows[i - 1].column;
    let reads = |text: &String| style.read(text, None).is_some();
    (0..starts.len())
        .filter(|i| !is_top(starts[*i]) || *i == 0 || reads(&own[*i]) && reads(&own[*i - 1]))
        .map(|i| starts[i])
        .collect()
}

/// The lists below headings that say so, as far as most of what is there can be read as entries
/// of one style.
pub(super) fn all<'d>(document: &TextPages<'d>) -> Result<Vec<List<'d>>, CoreError> {
    let last = document.page_count();
    let mut found = Vec::new();
    let mut body: Option<Rc<Body<'d>>> = None;
    for page in 1..=last {
        if !document.lines(page)?.iter().any(is_heading) {
            continue;
        }
        let pages = match &body {
            Some(pages) => pages.clone(),
            None => body
                .insert(Rc::new(body_lines(document, page..=last)?))
                .clone(),
        };
        for (i, _) in pages[&page]
            .iter()
            .enumerate()
            .filter(|(_, l)| is_heading(l))
        {
            let (rows, next) = rows_after(&pages, (page, i));
            let own = entries_of(&rows, labelled(&rows))
                .or_else(|| entries_of(&rows, hanging(&rows)))
                .or_else(|| entries_of(&rows, without_carried(&rows, spaced(&rows))));
            if let Some((starts, end)) = own {
                found.push(List {
                    starts: starts.iter().map(|i| rows[*i].at).collect(),
                    end: match rows.get(end) {
                        Some(row) => row.at,
                        None => next.unwrap_or((last + 1, 0)),
                    },
                    texts: texts(&rows[..end], &starts),
                    pages: pages.clone(),
                });
            }
        }
    }
    Ok(found)
}

/// The list with so many entries that are printed with their numbers from 1 on, from a page on.
/// It needs no heading and no style.
pub(super) fn numbered<'d>(
    document: &TextPages<'d>,
    page: i32,
    count: usize,
) -> Result<Option<List<'d>>, CoreError> {
    let last = document.page_count();
    let pages = Rc::new(body_lines(document, page..=last)?);
    let (mut rows, next) = rows_after(&pages, (page - 1, 0));
    let Some(first) = rows.iter().position(|row| label(&row.text) == Some(1)) else {
        return Ok(None);
    };
    rows.drain(..first);
    let own = cut(&rows, labelled(&rows)).filter(|(starts, ..)| starts.len() == count);
    Ok(own.map(|(starts, end, _)| List {
        starts: starts.iter().map(|i| rows[*i].at).collect(),
        end: match rows.get(end) {
            Some(row) => row.at,
            None => next.unwrap_or((last + 1, 0)),
        },
        texts: texts(&rows[..end], &starts),
        pages,
    }))
}

/// The longest one.
pub(super) fn longest<'l, 'd>(lists: &'l [List<'d>]) -> Option<&'l List<'d>> {
    lists.iter().max_by_key(|list| list.starts.len())
}
