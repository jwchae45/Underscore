//! The reference list Semantic Scholar has of a paper, asked for with the user's own key.

use crate::error::CoreError;
use crate::facade::Core;
use crate::identifiers::{identifier_from, Identifier};
use crate::openalex::budget::today_utc;
use crate::secret::Secret;
use reqwest::{redirect, StatusCode, Url};
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub(crate) const BASE_URL: &str = "https://api.semanticscholar.org";
/// The most papers one request may name.
const MAX_PAPERS: usize = 500;
/// A key allows one request a second.
const RATE_WINDOW: Duration = Duration::from_secs(1);
/// It can refuse a key for half a minute, and does not tell for how long.
const MAX_ATTEMPTS: u32 = 6;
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
#[serde(rename_all = "camelCase")]
struct CitingPaper {
    reference_count: Option<u64>,
    /// Null when the publisher keeps the list back.
    references: Option<Vec<ListedPaper>>,
}

impl CitingPaper {
    /// An answer has room for so many references. The lists beyond that are empty in it, and only
    /// the count tells that they are not.
    fn is_left_out(&self) -> bool {
        self.references.as_ref().is_some_and(Vec::is_empty) && self.reference_count > Some(0)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListedPaper {
    title: Option<String>,
    authors: Option<Vec<ListedAuthor>>,
    external_ids: Option<ExternalIds>,
}

#[derive(Serialize, Deserialize)]
struct ListedAuthor {
    name: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct ExternalIds {
    #[serde(rename = "DOI")]
    doi: Option<String>,
    #[serde(rename = "ArXiv")]
    arxiv_id: Option<String>,
    /// The number Microsoft Academic gave the paper. OpenAlex took these over as Work IDs.
    #[serde(rename = "MAG")]
    mag: Option<String>,
}

/// What Semantic Scholar knows the paper by.
fn id_of(paper: &Identifier) -> String {
    match paper {
        Identifier::Doi(doi) => format!("DOI:{doi}"),
        Identifier::ArxivId(id) => format!("ARXIV:{id}"),
    }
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
    /// paper. The lists of `others` are asked for with it and kept until they are wanted.
    pub(crate) async fn semantic_scholar_references(
        &self,
        key: &Secret<String>,
        paper: &Identifier,
        others: &[Identifier],
    ) -> Result<Vec<CitedPaper>, CoreError> {
        let library = self.library()?;
        let pool = library.store.pool();
        let own = id_of(paper);
        let kept: Vec<String> = sqlx::query_scalar("SELECT paper FROM semantic_scholar_lists")
            .fetch_all(pool)
            .await?;
        if !kept.contains(&own) {
            let mut asked = vec![own.clone()];
            for id in others.iter().map(id_of) {
                if !asked.contains(&id) && !kept.contains(&id) {
                    asked.push(id);
                }
            }
            asked.truncate(MAX_PAPERS);
            let lists = self.ask_for_lists(key, asked).await?;
            let mut tx = library.store.begin().await?;
            for (id, list) in lists {
                sqlx::query("INSERT OR REPLACE INTO semantic_scholar_lists (paper, cited) VALUES (?, ?)")
                    .bind(id)
                    .bind(serde_json::to_string(&list)?)
                    .execute(&mut *tx)
                    .await?;
            }
            tx.commit().await?;
        }
        let list: Option<String> =
            sqlx::query_scalar("SELECT cited FROM semantic_scholar_lists WHERE paper = ?")
                .bind(&own)
                .fetch_optional(pool)
                .await?;
        let list: Vec<ListedPaper> = match list {
            Some(list) => serde_json::from_str(&list)?,
            None => Vec::new(),
        };
        Ok(list.into_iter().map(CitedPaper::from).collect())
    }

    pub(crate) async fn forget_semantic_scholar_list(
        &self,
        paper: &Identifier,
    ) -> Result<(), CoreError> {
        sqlx::query("DELETE FROM semantic_scholar_lists WHERE paper = ?")
            .bind(id_of(paper))
            .execute(self.library()?.store.pool())
            .await?;
        Ok(())
    }

    /// The lists of these papers that came with that of the first one.
    async fn ask_for_lists(
        &self,
        key: &Secret<String>,
        mut papers: Vec<String>,
    ) -> Result<Vec<(String, Vec<ListedPaper>)>, CoreError> {
        let fields = "referenceCount,references.title,references.authors,references.externalIds";
        let mut lists = Vec::new();
        let Some(first) = papers.first().cloned() else {
            return Ok(lists);
        };
        loop {
            let ids = serde_json::json!({ "ids": papers });
            let body = self
                .ask_semantic_scholar(key, "paper/batch", &[("fields", fields)], Some(&ids))
                .await?;
            let Some(body) = body else {
                // How large an answer would be is only known when it is refused, which it also is
                // when none of the papers is known.
                if papers.len() == 1 {
                    lists.push((papers.remove(0), Vec::new()));
                    return Ok(lists);
                }
                papers.truncate(papers.len() / 2);
                tokio::time::sleep(RATE_WINDOW).await;
                continue;
            };
            let answers: Vec<Option<CitingPaper>> = serde_json::from_str(&body).map_err(|e| {
                CoreError::SemanticScholar(format!(
                    "the Semantic Scholar response did not have the expected shape: {e}"
                ))
            })?;
            let is_alone = papers.len() == 1;
            let mut left_out = Vec::new();
            for (id, paper) in papers.into_iter().zip(answers) {
                match paper {
                    Some(paper) if paper.is_left_out() && !is_alone => left_out.push(id),
                    paper => {
                        let list = paper.and_then(|paper| paper.references);
                        lists.push((id, list.unwrap_or_default()));
                    }
                }
            }
            if left_out.first() != Some(&first) {
                return Ok(lists);
            }
            papers = left_out;
            papers.truncate(papers.len().div_ceil(2));
            tokio::time::sleep(RATE_WINDOW).await;
        }
    }

    /// Fails with `KeyRejected` when Semantic Scholar rejects the key.
    pub(crate) async fn check_semantic_scholar(
        &self,
        key: &Secret<String>,
    ) -> Result<(), CoreError> {
        let any_paper = "paper/ARXIV:1706.03762";
        self.ask_semantic_scholar(key, any_paper, &[("fields", "title")], None)
            .await?;
        Ok(())
    }

    /// `None` when there is no such paper, or when a request with a body is refused as it is.
    async fn ask_semantic_scholar(
        &self,
        key: &Secret<String>,
        path: &str,
        query: &[(&str, &str)],
        body: Option<&serde_json::Value>,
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
            let request = match body {
                Some(body) => http.post(url.clone()).json(body),
                None => http.get(url.clone()),
            };
            let response = request
                .header("x-api-key", key.expose())
                .send()
                .await
                .map_err(unreachable)?;
            let status = response.status();
            if status == StatusCode::TOO_MANY_REQUESTS && attempt < MAX_ATTEMPTS {
                tokio::time::sleep(RATE_WINDOW * (1 << (attempt - 1))).await;
                attempt += 1;
                continue;
            }
            return match status {
                StatusCode::NOT_FOUND => Ok(None),
                StatusCode::BAD_REQUEST if body.is_some() => Ok(None),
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
