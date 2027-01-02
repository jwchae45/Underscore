//! The user's key rides the `api_key` query parameter, so no error may render a request URL.

use super::budget::{self, CostClass};
use super::model::{NamedSource, NamedWork, NamedWorksPage, RateLimitStatus, SourcesPage, Work, WorksPage};
use crate::error::CoreError;
use crate::secret::Secret;
use reqwest::{redirect, StatusCode, Url};
use serde::de::DeserializeOwned;
use sqlx::SqlitePool;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::time::Instant;

pub const MAX_OR_VALUES_PER_FILTER: usize = 100;
/// How many works a completion gives at most.
pub(crate) const MOST_COMPLETIONS: usize = 10;
const TITLE_FIELD: &str = "title.search";
const MAX_PER_PAGE: &str = "200";
/// OpenAlex refuses a longer request address.
const MAX_URL_BYTES: usize = 8190;
/// What [`Work`] holds.
const SELECT: &str = "id,type,doi,title,display_name,publication_year,publication_date,open_access,primary_location,best_oa_location,authorships,locations,referenced_works,cited_by_count";
/// A free key may send 30 requests a second, and 2 searches with more than 5 operators. OpenAlex
/// can refuse bursts below that, so requests start evenly spaced.
const REQUEST_EVERY: Duration = Duration::from_nanos(1_000_000_000 / 30);
const WIDE_SEARCH_EVERY: Duration = Duration::from_millis(500);
const MAX_OPERATORS: usize = 5;
const MAX_ATTEMPTS: u32 = 3;
const BACKOFF_BASE: Duration = Duration::from_millis(250);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug)]
pub(crate) enum ApiFailure {
    /// The budget is exhausted or the request rate was exceeded.
    RateLimited,
    /// The request could not be sent or answered. Never carries a URL.
    Transport(String),
    Status(u16),
    Decode(String),
    Unauthorized,
    Ledger(CoreError),
}

impl ApiFailure {
    pub(crate) fn into_error(self) -> CoreError {
        match self {
            ApiFailure::RateLimited => CoreError::BudgetExhausted,
            ApiFailure::Transport(detail) => {
                CoreError::Network(format!("the request to OpenAlex failed: {detail}"))
            }
            ApiFailure::Status(status) => {
                CoreError::OpenAlex(format!("OpenAlex answered with HTTP status {status}"))
            }
            ApiFailure::Decode(detail) => CoreError::OpenAlex(format!(
                "the OpenAlex response did not have the expected shape: {detail}"
            )),
            ApiFailure::Unauthorized => CoreError::KeyRejected("OpenAlex"),
            ApiFailure::Ledger(error) => error,
        }
    }
}

fn http() -> Result<&'static reqwest::Client, CoreError> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            // Redirects are followed only within the same host and never from https to http,
            // so the key in the query string cannot be carried to another origin.
            let policy = redirect::Policy::custom(|attempt| {
                if attempt.previous().len() > 5 {
                    return attempt.stop();
                }
                let Some(current) = attempt.previous().last() else { return attempt.stop() };
                let same_host = matches!((current.host_str(), attempt.url().host_str()), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b));
                let downgraded = current.scheme() == "https" && attempt.url().scheme() == "http";
                if same_host && !downgraded { attempt.follow() } else { attempt.stop() }
            });
            reqwest::Client::builder()
                .redirect(policy)
                .connect_timeout(CONNECT_TIMEOUT)
                .timeout(REQUEST_TIMEOUT)
                .build()
                .map_err(|e| e.without_url().to_string())
        })
        .as_ref()
        .map_err(|e| CoreError::Network(format!("the OpenAlex HTTP client could not be built: {e}")))
}

/// When the next request of a kind may start.
struct Pace(Mutex<Option<Instant>>);

static REQUESTS: Pace = Pace(Mutex::new(None));
static WIDE_SEARCHES: Pace = Pace(Mutex::new(None));

impl Pace {
    async fn wait(&self, every: Duration) {
        let turn = {
            let mut next = self.0.lock().unwrap_or_else(|p| p.into_inner());
            let turn = next.unwrap_or_else(Instant::now).max(Instant::now());
            *next = Some(turn + every);
            turn
        };
        tokio::time::sleep_until(turn).await;
    }
}

fn no_list() -> ApiFailure {
    ApiFailure::Decode("there is no such list at the configured address".to_owned())
}

fn list_filter(field: &str, values: &[String]) -> String {
    format!("{field}:{}", values.join("|"))
}

fn list_query(filter: &str) -> [(&str, &str); 3] {
    [
        ("filter", filter),
        ("select", SELECT),
        ("per-page", MAX_PER_PAGE),
    ]
}

pub(crate) struct OpenAlexClient {
    base: Url,
    api_key: Secret<String>,
    /// Holds the ledger every request is entered in, whatever its outcome.
    pool: SqlitePool,
}

impl OpenAlexClient {
    pub(crate) fn new(
        base_url: &str,
        api_key: Secret<String>,
        pool: SqlitePool,
    ) -> Result<OpenAlexClient, CoreError> {
        let base = Url::parse(&format!("{}/", base_url.trim_end_matches('/'))).map_err(|e| {
            CoreError::InvalidInput(format!("the OpenAlex base URL is not a URL: {e}"))
        })?;
        Ok(OpenAlexClient {
            base,
            api_key,
            pool,
        })
    }

    fn url(&self, path: &str, query: &[(&str, &str)]) -> Result<Url, CoreError> {
        let mut url = self
            .base
            .join(path.trim_start_matches('/'))
            .map_err(|e| CoreError::InvalidInput(format!("OpenAlex endpoint: {e}")))?;
        {
            let mut pairs = url.query_pairs_mut();
            for (key, value) in query {
                pairs.append_pair(key, value);
            }
            pairs.append_pair("api_key", self.api_key.expose());
        }
        Ok(url)
    }

    /// GET with backoff; no value on 404.
    pub(crate) async fn get_json<T: DeserializeOwned>(
        &self,
        class: CostClass,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<Option<T>, ApiFailure> {
        let url = self
            .url(path, query)
            .map_err(|e| ApiFailure::Transport(e.to_string()))?;
        let http = http().map_err(|e| ApiFailure::Transport(e.to_string()))?;
        let mut attempt = 0;
        loop {
            REQUESTS.wait(REQUEST_EVERY).await;
            budget::record(&self.pool, class)
                .await
                .map_err(ApiFailure::Ledger)?;
            let response = http
                .get(url.clone())
                .send()
                .await
                .map_err(|e| ApiFailure::Transport(e.without_url().to_string()))?;
            let status = response.status();
            if status == StatusCode::TOO_MANY_REQUESTS {
                let exhausted = ["x-ratelimit-remaining", "x-ratelimit-remaining-usd"]
                    .iter()
                    .any(|name| {
                        response
                            .headers()
                            .get(*name)
                            .and_then(|v| v.to_str().ok())
                            .and_then(|v| v.trim().parse::<f64>().ok())
                            .is_some_and(|remaining| remaining <= 0.0)
                    });
                attempt += 1;
                if attempt >= MAX_ATTEMPTS || exhausted {
                    return Err(ApiFailure::RateLimited);
                }
                tokio::time::sleep(BACKOFF_BASE.saturating_mul(1 << attempt)).await;
                continue;
            }
            if status == StatusCode::NOT_FOUND {
                return Ok(None);
            }
            if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
                return Err(ApiFailure::Unauthorized);
            }
            if !status.is_success() {
                return Err(ApiFailure::Status(status.as_u16()));
            }
            let body = response
                .text()
                .await
                .map_err(|e| ApiFailure::Transport(e.without_url().to_string()))?;
            return serde_json::from_str(&body)
                .map(Some)
                .map_err(|e| ApiFailure::Decode(e.to_string()));
        }
    }

    /// A work by its Work ID, or by a DOI as `doi:<doi>`.
    pub(crate) async fn work(&self, id: &str) -> Result<Option<Work>, ApiFailure> {
        let path = format!("works/{id}");
        self.get_json(CostClass::Singleton, &path, &[("select", SELECT)])
            .await
    }

    /// The works that have one of up to [`MAX_OR_VALUES_PER_FILTER`] values in a field.
    pub(crate) async fn works_with(
        &self,
        field: &str,
        values: &[String],
    ) -> Result<Vec<Work>, ApiFailure> {
        self.list(CostClass::List, field, values).await
    }

    /// The works whose title has all words of one of the phrases, best matches first. The longest
    /// phrases, which are lists of authors, are left out when the request would be too long.
    pub(crate) async fn works_titled(&self, phrases: &[String]) -> Result<Vec<Work>, ApiFailure> {
        let mut phrases = phrases.to_vec();
        phrases.sort_by_key(String::len);
        while !self
            .is_accepted(&phrases)
            .map_err(|e| ApiFailure::Transport(e.to_string()))?
        {
            phrases.pop();
        }
        if phrases.is_empty() {
            return Ok(Vec::new());
        }
        if phrases.len() > MAX_OPERATORS + 1 {
            WIDE_SEARCHES.wait(WIDE_SEARCH_EVERY).await;
        }
        self.list(CostClass::Search, TITLE_FIELD, &phrases).await
    }

    /// Phrases split, in their order, into searches that OpenAlex accepts.
    pub(crate) fn title_searches(&self, phrases: &[String]) -> Result<Vec<Vec<String>>, CoreError> {
        let mut searches: Vec<Vec<String>> = Vec::new();
        for phrase in phrases {
            let mut longer = searches.last().cloned().unwrap_or_default();
            longer.push(phrase.clone());
            match searches.last_mut() {
                Some(last) if longer.len() <= MAX_OR_VALUES_PER_FILTER && self.is_accepted(&longer)? => {
                    *last = longer
                }
                _ => searches.push(vec![phrase.clone()]),
            }
        }
        Ok(searches)
    }

    /// Whether the address of a search is short enough.
    fn is_accepted(&self, phrases: &[String]) -> Result<bool, CoreError> {
        let url = self.url("works", &list_query(&list_filter(TITLE_FIELD, phrases)))?;
        Ok(url.as_str().len() <= MAX_URL_BYTES)
    }

    async fn list(
        &self,
        class: CostClass,
        field: &str,
        values: &[String],
    ) -> Result<Vec<Work>, ApiFailure> {
        let filter = list_filter(field, values);
        let page: Option<WorksPage> = self.get_json(class, "works", &list_query(&filter)).await?;
        page.map(|page| page.results).ok_or_else(no_list)
    }

    /// The works that pass a filter, the best matches of a search first, else the most cited.
    pub(crate) async fn works_that_fit(
        &self,
        filter: &str,
        is_search: bool,
        limit: usize,
    ) -> Result<Vec<Work>, ApiFailure> {
        let (class, sort) = match is_search {
            true => (CostClass::Search, "relevance_score:desc"),
            false => (CostClass::List, "cited_by_count:desc"),
        };
        let limit = limit.to_string();
        let query = [
            ("filter", filter),
            ("select", SELECT),
            ("per-page", limit.as_str()),
            ("sort", sort),
        ];
        let page: Option<WorksPage> = self.get_json(class, "works", &query).await?;
        page.map(|page| page.results).ok_or_else(no_list)
    }

    /// Conferences, journals and other venues by words of a name they go by, best matches first.
    pub(crate) async fn sources_called(&self, name: &str) -> Result<Vec<NamedSource>, ApiFailure> {
        let query = [
            ("search", name),
            ("select", "id,display_name"),
            ("per-page", MAX_PER_PAGE),
        ];
        let page: Option<SourcesPage> = self.get_json(CostClass::Search, "sources", &query).await?;
        page.map(|page| page.results).ok_or_else(no_list)
    }

    /// Conferences, journals and other venues that a text being typed may become. OpenAlex asks
    /// nothing for this.
    pub(crate) async fn sources_completing(
        &self,
        text: &str,
    ) -> Result<Vec<NamedSource>, ApiFailure> {
        let page: Option<SourcesPage> = self
            .get_json(CostClass::Singleton, "autocomplete/sources", &[("q", text)])
            .await?;
        page.map(|page| page.results).ok_or_else(no_list)
    }

    /// The most cited works whose title a text being typed may become. OpenAlex asks nothing for this.
    pub(crate) async fn works_completing(&self, text: &str) -> Result<Vec<NamedWork>, ApiFailure> {
        let page: Option<NamedWorksPage> = self
            .get_json(CostClass::Singleton, "autocomplete/works", &[("q", text)])
            .await?;
        page.map(|page| page.results).ok_or_else(no_list)
    }

    /// The ids of up to [`MOST_COMPLETIONS`] works whose title has a text in it, by an author and from some years.
    /// OpenAlex asks nothing for this.
    pub(crate) async fn works_called(
        &self,
        text: &str,
        author: &str,
        years: std::ops::RangeInclusive<i32>,
    ) -> Result<Vec<String>, ApiFailure> {
        let (from, to) = years.into_inner();
        let filter = format!("raw_author_name.search:{author},publication_year:{from}-{to}");
        let query = [("q", text), ("filter", filter.as_str())];
        let page: Option<NamedWorksPage> = self
            .get_json(CostClass::Singleton, "autocomplete/works", &query)
            .await?;
        let works = page.map(|page| page.results).ok_or_else(no_list)?;
        Ok(works.iter().map(NamedWork::openalex_id).collect())
    }

    pub(crate) async fn rate_limit(&self) -> Result<Option<RateLimitStatus>, ApiFailure> {
        self.get_json(CostClass::Singleton, "rate-limit", &[]).await
    }
}
