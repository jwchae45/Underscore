//! Which work a PDF is, from what its first page prints.

use super::model::Work;
use super::resolver::{full_name, search_words, squashed, surname, Known, Printed};
use super::OpenAlex;
use crate::error::CoreError;
use crate::extraction::entries::joined;
use crate::identifiers::{printed_arxiv_id, Identifier};
use crate::papers::PaperIdentity;
use crate::pdf::text::{Direction, TextLine};
use std::collections::HashSet;

/// A title is searched for as the words of all its lines, whichever lines those are.
const MAX_TITLE_LINES: usize = 4;

pub(super) struct TitlePage {
    lines: Vec<TextLine>,
    printed: Printed,
}

impl TitlePage {
    pub(super) fn new(lines: Vec<TextLine>) -> TitlePage {
        let text: Vec<String> = lines.iter().map(TextLine::text).collect();
        TitlePage {
            printed: Printed::new(&text.join("\n")),
            lines,
        }
    }

    pub(super) fn is_blank(&self) -> bool {
        self.printed.is_blank()
    }

    /// The arXiv id the page is stamped with. arXiv prints it up the margin, which tells it from an
    /// id the paper cites.
    pub(super) fn stamp(&self) -> Option<Identifier> {
        let upward = self.lines.iter().filter(|l| l.direction == Direction::Up);
        upward
            .filter_map(|line| printed_arxiv_id(&line.text()))
            .map(Identifier::ArxivId)
            .next()
    }

    /// Whether the work a stamp led to is meant by it, as for the id of a reference.
    pub(super) fn is_stamped_as(&self, work: &Work) -> bool {
        Known::new(work.clone()).is_meant_by(&self.printed)
    }

    /// Whether the page prints the whole title of a work on lines of its own and all its authors,
    /// each by some spelling of the name that `printed_as` gives.
    fn has(&self, work: &Work, printed_as: fn(&str) -> String) -> bool {
        let title = squashed(work.resolved_title().unwrap_or_default());
        !work.authorships.is_empty()
            && self.printed.has_lines(&title)
            && work.authorships.iter().all(|authorship| {
                authorship
                    .names()
                    .any(|name| self.printed.has_name(&printed_as(name)))
            })
    }

    /// Whether the page is that of the work the name of its file led to.
    pub(super) fn is_of(&self, work: &Work) -> bool {
        self.has(work, surname)
    }

    /// As [`Self::is_stamped_as`] and [`Self::is_of`], for what arXiv says of a paper.
    pub(super) fn is_described(&self, paper: &PaperIdentity, is_stamped: bool) -> bool {
        let title = squashed(paper.title.as_deref().unwrap_or_default());
        let mut names = paper.authors.iter().map(|name| surname(name));
        if is_stamped {
            return self.printed.has_title(&title)
                || names.any(|name| self.printed.has_name(&name));
        }
        !paper.authors.is_empty()
            && self.printed.has_lines(&title)
            && names.all(|name| self.printed.has_name(&name))
    }

    /// The words of every run of lines a title may take.
    fn runs(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        (0..self.lines.len())
            .flat_map(|from| (1..=MAX_TITLE_LINES).map(move |count| (from, from + count)))
            .filter_map(|(from, to)| self.lines.get(from..to))
            .filter_map(|run| search_words(&joined(run.iter().map(TextLine::text))))
            .filter(|words| seen.insert(words.clone()))
            .collect()
    }

    /// Searches for the title among all lines of the page. Of several records of the paper the one
    /// cited most is taken. Surnames would not tell the paper from others: a label in a figure can be
    /// the title of a work whose author is called like a word of the text.
    pub(super) async fn search(&self, openalex: &OpenAlex<'_>) -> Result<Option<Work>, CoreError> {
        for phrases in openalex.title_searches(&self.runs()).await? {
            let found = openalex.works_titled(&phrases).await?;
            let own = found
                .into_iter()
                .filter(|work| self.has(work, full_name))
                .max_by_key(|work| {
                    let title = squashed(work.resolved_title().unwrap_or_default());
                    (title.len(), work.authorships.len(), work.cited_by_count)
                });
            if own.is_some() {
                return Ok(own);
            }
        }
        Ok(None)
    }
}
