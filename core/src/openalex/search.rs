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
    /// The short name of a conference or journal or words of its whole one. A year may follow,
    /// it counts when no other is given.
    #[serde(default)]
    pub venue: Option<String>,
    /// The venue itself, from [`OpenAlex::venues_called`]. Then `venue` counts only for its year.
    #[serde(default)]
    pub venue_id: Option<String>,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundVenue {
    /// None for one that is found by its short name.
    pub id: Option<String>,
    /// None when only the short name is known.
    pub name: Option<String>,
    pub short: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalledWork {
    pub openalex_id: String,
    pub title: String,
    /// The first ones, as one text.
    pub authors: Option<String>,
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

fn years(from: Option<i32>, to: Option<i32>) -> Option<String> {
    let year = |year: Option<i32>| year.map_or(String::new(), |year| year.to_string());
    (from.is_some() || to.is_some()).then(|| format!("{}-{}", year(from), year(to)))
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
        let (venue, year) = venues::without_year(query.venue.as_deref().unwrap_or_default());
        let year = year.filter(|_| query.year_from.is_none() && query.year_to.is_none());
        let years = years(query.year_from.or(year), query.year_to.or(year));
        filters.extend(years.map(|years| format!("publication_year:{years}")));
        let known = venues::names_of(venue);
        let venue = words(&Some(venue.to_owned()));
        if filters.is_empty() && venue.is_none() {
            return Err(CoreError::InvalidInput(
                "A search needs a title, an author, a venue or a year.".to_owned(),
            ));
        }
        let client = self.client().await?;
        let mut venues = Vec::new();
        if let Some(id) = &query.venue_id {
            filters.push(format!("locations.source.id:{id}"));
        } else if let Some(name) = venue {
            let mut sources = Vec::new();
            if let Some((short, names)) = known {
                let names: Vec<_> = names.iter().map(|name| format!("\"{name}\"")).collect();
                sources = self
                    .ask(&client, client.sources_called(&names.join(" OR ")))
                    .await?;
                sources.retain(|source| {
                    venues::short_name(&source.display_name).as_deref() == Some(short)
                });
            }
            if sources.is_empty() {
                sources = self.ask(&client, client.sources_called(&name)).await?;
            }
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

    /// The works whose title begins as a text that is still being typed. OpenAlex asks nothing for
    /// this.
    pub async fn works_titled_so(&self, typed: &str) -> Result<Vec<CalledWork>, CoreError> {
        let typed = typed.trim();
        if typed.is_empty() {
            return Ok(Vec::new());
        }
        let client = self.client().await?;
        let works = self.ask(&client, client.works_completing(typed)).await?;
        let called = works.into_iter().filter_map(|work| {
            Some(CalledWork {
                openalex_id: work.openalex_id(),
                title: work.display_name?,
                authors: work.hint,
            })
        });
        Ok(called.collect())
    }

    /// What a text that is still being typed may stand for, venues known by a short name first.
    /// OpenAlex asks nothing for this.
    pub async fn venues_called(&self, typed: &str) -> Result<Vec<FoundVenue>, CoreError> {
        let (typed, _) = venues::without_year(typed);
        if typed.is_empty() {
            return Ok(Vec::new());
        }
        let by_short = |short: &str| FoundVenue {
            id: None,
            name: None,
            short: Some(short.to_owned()),
        };
        let mut found: Vec<_> = venues::short_names(typed).map(by_short).collect();
        let client = self.client().await?;
        for source in self.ask(&client, client.sources_completing(typed)).await? {
            let short = venues::short_name(&source.display_name);
            let same = found.iter_mut().find(|venue| venue.short == short);
            match same.filter(|_| short.is_some()) {
                Some(venue) => {
                    venue.name.get_or_insert(source.display_name);
                }
                None => found.push(FoundVenue {
                    id: Some(strip_openalex_prefix(&source.id).to_owned()),
                    name: Some(source.display_name),
                    short,
                }),
            }
        }
        Ok(found)
    }
}
