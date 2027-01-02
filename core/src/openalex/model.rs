//! Every enumeration OpenAlex controls is kept as a string: a new value upstream is data, never a
//! failure.

use crate::identifiers::{identifier_from, Identifier};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Work {
    pub id: String,
    #[serde(rename = "type", default)]
    pub work_type: Option<String>,
    pub doi: Option<String>,
    pub title: Option<String>,
    pub display_name: Option<String>,
    pub publication_year: Option<i32>,
    #[serde(default)]
    pub publication_date: Option<String>,
    pub open_access: OpenAccess,
    #[serde(default)]
    pub primary_location: Option<Location>,
    #[serde(default)]
    pub best_oa_location: Option<Location>,
    #[serde(default)]
    pub authorships: Vec<Authorship>,
    #[serde(default)]
    pub locations: Vec<Location>,
    #[serde(default)]
    pub referenced_works: Vec<String>,
    #[serde(default)]
    pub cited_by_count: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OpenAccess {
    pub is_oa: bool,
    pub oa_status: Option<String>,
    pub oa_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Location {
    pub is_oa: bool,
    pub pdf_url: Option<String>,
    pub landing_page_url: Option<String>,
    pub license: Option<String>,
    pub version: Option<String>,
    pub source: Option<Source>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Source {
    pub display_name: Option<String>,
    #[serde(rename = "type")]
    pub source_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Authorship {
    pub author_position: Option<String>,
    pub raw_author_name: Option<String>,
    pub author: Option<AuthorRef>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct AuthorRef {
    pub id: Option<String>,
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WorksPage {
    pub results: Vec<Work>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NamedSource {
    pub id: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SourcesPage {
    pub results: Vec<NamedSource>,
}

/// A work as the completion of a typed title names it.
#[derive(Debug, Clone, Deserialize)]
pub struct NamedWork {
    id: String,
    pub display_name: Option<String>,
    /// The first authors.
    pub hint: Option<String>,
}

impl NamedWork {
    pub fn openalex_id(&self) -> String {
        self.id.rsplit('/').next().unwrap_or(&self.id).to_owned()
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct NamedWorksPage {
    pub results: Vec<NamedWork>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RateLimitStatus {
    pub rate_limit: RateLimitBudget,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RateLimitBudget {
    #[serde(default)]
    pub daily_budget_usd: f64,
    #[serde(default)]
    pub daily_remaining_usd: f64,
    #[serde(default)]
    pub credits_limit: i64,
    #[serde(default)]
    pub credits_remaining: i64,
    #[serde(default)]
    pub resets_in_seconds: u64,
}

impl RateLimitBudget {
    pub fn is_exhausted(&self) -> bool {
        self.daily_remaining_usd <= 0.0 || self.credits_remaining <= 0
    }
}

pub(crate) fn strip_openalex_prefix(value: &str) -> &str {
    value.strip_prefix("https://openalex.org/").unwrap_or(value)
}

impl Authorship {
    /// The name as printed on the work and as OpenAlex spells it.
    pub(crate) fn names(&self) -> impl Iterator<Item = &str> {
        let known = self.author.as_ref().and_then(|a| a.display_name.as_deref());
        self.raw_author_name.as_deref().into_iter().chain(known)
    }
}

impl Work {
    pub fn openalex_id(&self) -> &str {
        strip_openalex_prefix(&self.id)
    }

    pub fn resolved_title(&self) -> Option<&str> {
        self.title.as_deref().or(self.display_name.as_deref())
    }

    pub fn normalized_doi(&self) -> Option<String> {
        self.doi.as_deref().map(|d| {
            d.strip_prefix("https://doi.org/")
                .unwrap_or(d)
                .to_ascii_lowercase()
        })
    }

    /// Where it was published.
    pub fn venue(&self) -> Option<&str> {
        let source = self.primary_location.as_ref()?.source.as_ref()?;
        source.display_name.as_deref()
    }

    /// Every DOI and arXiv id the work is published under, its main one first.
    pub fn identifiers(&self) -> Vec<Identifier> {
        let pages = self
            .locations
            .iter()
            .filter_map(|location| location.landing_page_url.as_deref());
        let mut found = Vec::new();
        for identifier in self
            .doi
            .as_deref()
            .into_iter()
            .chain(pages)
            .filter_map(identifier_from)
        {
            if !found.contains(&identifier) {
                found.push(identifier);
            }
        }
        found
    }

    pub fn license(&self) -> Option<&str> {
        self.best_oa_location
            .as_ref()
            .and_then(|l| l.license.as_deref())
    }

    pub fn referenced_work_ids(&self) -> Vec<String> {
        self.referenced_works
            .iter()
            .map(|id| strip_openalex_prefix(id).to_owned())
            .collect()
    }

    pub fn authors(&self) -> Vec<crate::references::Author> {
        self.authorships
            .iter()
            .filter_map(|a| {
                let name = a
                    .raw_author_name
                    .clone()
                    .or_else(|| a.author.as_ref().and_then(|au| au.display_name.clone()))?;
                Some(crate::references::Author {
                    position: a.author_position.clone().unwrap_or_default(),
                    name,
                })
            })
            .collect()
    }

    /// The authors' names, as printed on the work and as OpenAlex spells them.
    pub(crate) fn author_names(&self) -> impl Iterator<Item = &str> {
        self.authorships.iter().flat_map(Authorship::names)
    }

    /// Whether the work's best open-access location carries a licence that permits
    /// redistribution. Recorded as data; nothing is re-served by this application.
    pub fn redistributable(&self) -> bool {
        const PERMISSIVE: [&str; 8] = [
            "cc-by",
            "cc-by-sa",
            "cc-by-nc",
            "cc-by-nd",
            "cc-by-nc-sa",
            "cc-by-nc-nd",
            "cc0",
            "public-domain",
        ];
        if !self.open_access.is_oa {
            return false;
        }
        if matches!(
            self.open_access
                .oa_status
                .as_deref()
                .map(|s| s.trim().to_ascii_lowercase())
                .as_deref(),
            Some("closed" | "bronze")
        ) {
            return false;
        }
        self.license()
            .map(|l| PERMISSIVE.contains(&l.trim().to_ascii_lowercase().as_str()))
            .unwrap_or(false)
    }

    pub fn summary(&self) -> WorkSummary {
        WorkSummary {
            openalex_id: self.openalex_id().to_owned(),
            title: self.resolved_title().map(str::to_owned),
            year: self.publication_year,
            doi: self.normalized_doi(),
            is_oa: self.open_access.is_oa,
            oa_status: self.open_access.oa_status.clone(),
            license: self.license().map(str::to_owned),
            redistributable: self.redistributable(),
            cited_by_count: self.cited_by_count,
            authors: self.authors(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkSummary {
    pub openalex_id: String,
    pub title: Option<String>,
    pub year: Option<i32>,
    pub doi: Option<String>,
    pub is_oa: bool,
    pub oa_status: Option<String>,
    pub license: Option<String>,
    pub redistributable: bool,
    pub cited_by_count: i64,
    pub authors: Vec<crate::references::Author>,
}
