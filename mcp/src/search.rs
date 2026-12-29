//! The printed lines around the places a text stands in.

use crate::server::PageTexts;
use underscore_core::find::Needle;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub struct Found {
    pub matches: usize,
    /// The printed lines the matches are in, with the one before and the one after.
    pub lines: Range<usize>,
}

/// What [`find`] gives for each page of each paper, in their order.
pub fn find_in_all(papers: &[PageTexts], needle: &Needle) -> Vec<Vec<Vec<Found>>> {
    let next = AtomicUsize::new(0);
    let all = Mutex::new(Vec::with_capacity(papers.len()));
    let at_once = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..at_once.min(papers.len()) {
            // Each takes the next paper as soon as it is done with one, as some are far longer.
            scope.spawn(|| loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some(pages) = papers.get(at) else { break };
                let in_page = |text: &String| find(&text.lines().collect::<Vec<_>>(), needle);
                let found = pages.iter().map(in_page).collect();
                all.lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .push((at, found));
            });
        }
    });
    let mut all: Vec<(usize, Vec<Vec<Found>>)> =
        all.into_inner().unwrap_or_else(|p| p.into_inner());
    all.sort_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, found)| found).collect()
}

/// Every place on a page, those that start and end in the same lines together.
fn find(lines: &[&str], needle: &Needle) -> Vec<Found> {
    let mut spans: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for span in needle.find_in(lines) {
        *spans.entry((span.first.0, span.last.0)).or_default() += 1;
    }
    spans
        .into_iter()
        .map(|((first, last), matches)| Found {
            matches,
            lines: first.saturating_sub(1)..lines.len().min(last + 2),
        })
        .collect()
}
