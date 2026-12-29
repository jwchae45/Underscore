//! Finding works by what the user knows of them.

use super::client::MAX_OR_VALUES_PER_FILTER;
use super::model::strip_openalex_prefix;
use super::OpenAlex;
use crate::error::CoreError;
use crate::references::Author;
use crate::venues;
use serde::{Deserialize, Serialize};

const MAX_FOUND: usize = 20;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkQuery {
    /// Words of the title in any order.
    #[serde(default)]
    pub title: Option<String>,
    /// One name.
    #[serde(default)]
    pub author: Option<String>,
    /// Words of the full name of a conference or journal. OpenAlex knows few by a short name.
    #[serde(default)]
    pub venue: Option<String>,
    #[serde(default)]
    pub year_from: Option<i32>,
    #[serde(default)]
    pub year_to: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundWork {
    pub openalex_id: String,
    pub title: Option<String>,
    pub authors: Vec<Author>,
    pub year: Option<i32>,
    pub venue: Option<String>,
    /// What the venue is called in short, when that is known.
    pub venue_short: Option<String>,
    pub cited_by_count: i64,
    pub is_oa: bool,
    pub is_held: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkSearch {
    pub works: Vec<FoundWork>,
    /// The conferences and journals that `venue` was taken for, the best match first.
    pub venues: Vec<String>,
}

/// The words of a text, without the signs and capitals that OpenAlex reads as operators.
fn words(text: &Option<String>) -> Option<String> {
    let words: Vec<String> = text
        .as_deref()
        .unwrap_or_default()
        .split(|c: char| !c.is_alphanumeric() && c != '\'' && c != '\u{2019}')
        .filter(|word| word.contains(char::is_alphanumeric))
        .map(str::to_lowercase)
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

fn years(query: &WorkQuery) -> Option<String> {
    let year = |year: Option<i32>| year.map_or(String::new(), |year| year.to_string());
    (query.year_from.is_some() || query.year_to.is_some())
        .then(|| format!("{}-{}", year(query.year_from), year(query.year_to)))
}

impl OpenAlex<'_> {
    /// Up to 20 works that fit all that is given, the best match first, or the most cited first
    /// when neither a title nor an author is given. Fails with `InvalidInput` when nothing is.
    pub async fn search(&self, query: &WorkQuery) -> Result<WorkSearch, CoreError> {
        let mut filters = Vec::new();
        filters.extend(words(&query.title).map(|words| format!("title.search:{words}")));
        // Bylines read "Ada Lovelace", "Ada K. Lovelace" and "Lovelace, Ada"; two steps apart
        // covers them within one name.
        filters.extend(
            words(&query.author).map(|name| format!("raw_author_name.search:\"{name}\"~2")),
        );
        let is_search = !filters.is_empty();
        filters.extend(years(query).map(|years| format!("publication_year:{years}")));
        let venue = words(&query.venue);
        if filters.is_empty() && venue.is_none() {
            return Err(CoreError::InvalidInput(
                "A search needs a title, an author, a venue or a year.".to_owned(),
            ));
        }
        let client = self.client().await?;
        let mut venues = Vec::new();
        if let Some(name) = venue {
            let sources = self.ask(&client, client.sources_called(&name)).await?;
            if sources.is_empty() {
                return Ok(WorkSearch {
                    works: Vec::new(),
                    venues,
                });
            }
            let ids: Vec<&str> = sources
                .iter()
                .take(MAX_OR_VALUES_PER_FILTER)
                .map(|source| strip_openalex_prefix(&source.id))
                .collect();
            filters.push(format!("locations.source.id:{}", ids.join("|")));
            venues.extend(sources.into_iter().map(|source| source.display_name));
        }
        let filter = filters.join(",");
        let request = client.works_that_fit(&filter, is_search, MAX_FOUND);
        let works = self.ask(&client, request).await?;
        self.cache(&works).await?;
        let papers = self.core.papers();
        let works = works
            .iter()
            .map(|work| {
                let venue = work.venue().map(str::to_owned);
                Ok(FoundWork {
                    openalex_id: work.openalex_id().to_owned(),
                    title: work.resolved_title().map(str::to_owned),
                    authors: work.authors(),
                    year: work.publication_year,
                    venue_short: venue.as_deref().and_then(venues::short_name),
                    venue,
                    cited_by_count: work.cited_by_count,
                    is_oa: work.open_access.is_oa,
                    is_held: papers.is_held(work.openalex_id())?,
                })
            })
            .collect::<Result<_, CoreError>>()?;
        Ok(WorkSearch { works, venues })
    }
}
