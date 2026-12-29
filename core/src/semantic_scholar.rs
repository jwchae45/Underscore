//! The reference list Semantic Scholar has of a paper, asked for with the user's own key.

use crate::error::CoreError;
use crate::facade::Core;
use crate::identifiers::{identifier_from, Identifier};
use crate::openalex::budget::today_utc;
use crate::secret::Secret;
use reqwest::{redirect, StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::time::Duration;

const BASE_URL: &str = "https://api.semanticscholar.org";
/// The most one answer carries.
const MAX_REFERENCES: &str = "1000";
/// A key allows one request a second.
const RATE_WINDOW: Duration = Duration::from_secs(1);
const MAX_ATTEMPTS: u32 = 3;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// The name in `settings` of what was sent today.
const SENT: &str = "semantic_scholar_sent";

/// What this library asked for. Semantic Scholar itself does not tell how much a key was used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SemanticScholarUse {
    pub requests_today: i64,
    /// The papers whose references it was asked for.
    pub papers_asked: i64,
}

pub(crate) struct CitedPaper {
    pub title: String,
    pub authors: Vec<String>,
    pub identifiers: Vec<Identifier>,
    /// Its Work ID in OpenAlex, for a paper without any identifier.
    pub work_id: Option<String>,
}

#[derive(Deserialize)]
struct ReferenceList {
    /// Null when the publisher keeps the list back.
    data: Option<Vec<ListedReference>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedReference {
    cited_paper: ListedPaper,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedPaper {
    title: Option<String>,
    authors: Option<Vec<ListedAuthor>>,
    external_ids: Option<ExternalIds>,
}

#[derive(Deserialize)]
struct ListedAuthor {
    name: Option<String>,
}

#[derive(Default, Deserialize)]
struct ExternalIds {
    #[serde(rename = "DOI")]
    doi: Option<String>,
    #[serde(rename = "ArXiv")]
    arxiv_id: Option<String>,
    /// The number Microsoft Academic gave the paper. OpenAlex took these over as Work IDs.
    #[serde(rename = "MAG")]
    mag: Option<String>,
}

impl From<ListedPaper> for CitedPaper {
    fn from(paper: ListedPaper) -> CitedPaper {
        let ids = paper.external_ids.unwrap_or_default();
        let identifiers: Vec<Identifier> = ids
            .arxiv_id
            .map(Identifier::ArxivId)
            .into_iter()
            .chain(ids.doi.as_deref().and_then(identifier_from))
            .collect();
        CitedPaper {
            work_id: ids
                .mag
                .filter(|_| identifiers.is_empty())
                .map(|number| format!("W{number}")),
            identifiers,
            title: paper.title.unwrap_or_default(),
            authors: paper
                .authors
                .unwrap_or_default()
                .into_iter()
                .filter_map(|author| author.name)
                .collect(),
        }
    }
}

impl Core {
    pub async fn semantic_scholar_use(&self) -> Result<SemanticScholarUse, CoreError> {
        let library = self.library()?;
        let pool = library.store.pool();
        let requests_today: Option<i64> = sqlx::query_scalar(
            "SELECT json_extract(value, '$.requests') FROM settings \
             WHERE key = ? AND json_extract(value, '$.day') = ?",
        )
        .bind(SENT)
        .bind(today_utc())
        .fetch_optional(pool)
        .await?;
        let papers_asked =
            sqlx::query_scalar("SELECT COUNT(*) FROM extractions WHERE semantic_scholar_asked = 1")
                .fetch_one(pool)
                .await?;
        Ok(SemanticScholarUse {
            requests_today: requests_today.unwrap_or(0),
            papers_asked,
        })
    }

    async fn count_request_to_semantic_scholar(&self) -> Result<(), CoreError> {
        // A key can be checked before there is a library.
        let Ok(library) = self.library() else {
            return Ok(());
        };
        sqlx::query(
            "INSERT INTO settings (key, value) VALUES (?, json_object('day', ?, 'requests', 1)) \
             ON CONFLICT(key) DO UPDATE SET value = \
             CASE json_extract(settings.value, '$.day') WHEN json_extract(excluded.value, '$.day') \
             THEN json_set(settings.value, '$.requests', json_extract(settings.value, '$.requests') + 1) \
             ELSE excluded.value END",
        )
        .bind(SENT)
        .bind(today_utc())
        .execute(library.store.pool())
        .await?;
        Ok(())
    }

    /// What the paper cites, as far as Semantic Scholar knows; empty when it does not know the
    /// paper.
    pub(crate) async fn semantic_scholar_references(
        &self,
        key: &Secret<String>,
        paper: &Identifier,
    ) -> Result<Vec<CitedPaper>, CoreError> {
        let paper = match paper {
            Identifier::Doi(doi) => format!("DOI:{doi}"),
            Identifier::ArxivId(id) => format!("ARXIV:{id}"),
        };
        let query = [
            ("fields", "title,authors,externalIds"),
            ("limit", MAX_REFERENCES),
        ];
        let body = self
            .ask_semantic_scholar(key, &format!("paper/{paper}/references"), &query)
            .await?;
        let Some(body) = body else {
            return Ok(Vec::new());
        };
        let list: ReferenceList = serde_json::from_str(&body).map_err(|e| {
            CoreError::SemanticScholar(format!(
                "the Semantic Scholar response did not have the expected shape: {e}"
            ))
        })?;
        Ok(list
            .data
            .unwrap_or_default()
            .into_iter()
            .map(|reference| reference.cited_paper.into())
            .collect())
    }

    /// Fails with `KeyRejected` when Semantic Scholar rejects the key.
    pub(crate) async fn check_semantic_scholar(
        &self,
        key: &Secret<String>,
    ) -> Result<(), CoreError> {
        let any_paper = "paper/ARXIV:1706.03762";
        self.ask_semantic_scholar(key, any_paper, &[("fields", "title")])
            .await?;
        Ok(())
    }

    /// `None` when there is no such paper.
    async fn ask_semantic_scholar(
        &self,
        key: &Secret<String>,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Option<String>, CoreError> {
        let unreachable = |e: reqwest::Error| {
            CoreError::Network(format!(
                "the request to Semantic Scholar failed: {}",
                e.without_url()
            ))
        };
        let base = self.config().semantic_scholar_url.as_deref();
        let url = format!("{}/graph/v1/{path}", base.unwrap_or(BASE_URL));
        let url = Url::parse_with_params(&url, query)
            .map_err(|e| CoreError::InvalidInput(format!("Semantic Scholar endpoint: {e}")))?;
        let http = reqwest::Client::builder()
            // The key is in a header, which a redirect would carry to another host.
            .redirect(redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(unreachable)?;
        let mut attempt = 1;
        loop {
            self.count_request_to_semantic_scholar().await?;
            let response = http
                .get(url.clone())
                .header("x-api-key", key.expose())
                .send()
                .await
                .map_err(unreachable)?;
            let status = response.status();
            if status == StatusCode::TOO_MANY_REQUESTS && attempt < MAX_ATTEMPTS {
                attempt += 1;
                tokio::time::sleep(RATE_WINDOW).await;
                continue;
            }
            return match status {
                StatusCode::NOT_FOUND => Ok(None),
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                    Err(CoreError::KeyRejected("Semantic Scholar"))
                }
                _ if status.is_success() => Ok(Some(response.text().await.map_err(unreachable)?)),
                _ => Err(CoreError::SemanticScholar(format!(
                    "Semantic Scholar answered with HTTP status {}",
                    status.as_u16()
                ))),
            };
        }
    }
}
