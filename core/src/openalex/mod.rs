//! OpenAlex with the user's own key; every work fetched is cached and never re-requested.

pub mod budget;
pub(crate) mod client;
pub mod model;
pub(crate) mod resolver;
mod search;
mod title_page;

use crate::address::{identify, Named};
use crate::arxiv::{arxiv_id, identity_of};
use crate::credentials::{pasted_key, OPENALEX_ACCOUNT};
use crate::error::CoreError;
use crate::extraction::{Asked, ExtractionView, Reference};
use crate::facade::Core;
use crate::identifiers::{arxiv_id_from, identifier_from, Identifier};
use crate::papers::LocalPaper;
use crate::references::{self, ProjectReference};
use crate::secret::Secret;
use crate::util::now;
use budget::{BudgetGate, LedgerDay};
use tokio::task::{JoinError, JoinSet};
use client::{ApiFailure, OpenAlexClient, MAX_OR_VALUES_PER_FILTER};
use model::{RateLimitBudget, Work, WorkSummary};
use serde::{Deserialize, Serialize};
use sqlx::AssertSqlSafe;
use std::collections::HashMap;
use std::future::Future;
use title_page::TitlePage;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenAlexStatus {
    pub configured: bool,
    pub fault: Option<String>,
    pub base_url: String,
    pub today: LedgerDay,
    /// Seconds until the gate reopens after an exhausted budget, when it is closed.
    pub exhausted_for_seconds: Option<u64>,
    pub reported_reset_seconds: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenAlexBudget {
    pub daily_usd: f64,
    pub remaining_usd: f64,
    pub resets_in_seconds: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PromotionOutcome {
    Promoted {
        from: String,
        to: String,
        work: WorkSummary,
    },
    AlreadyResolved {
        paper_key: String,
    },
    /// The paper carries neither a DOI nor an arXiv id, and its first page has no text to search with.
    NoIdentity {
        paper_key: String,
    },
    /// arXiv told title and authors, the work is still to be found.
    Described {
        paper_key: String,
    },
    /// OpenAlex knows no such work.
    NotFound {
        paper_key: String,
    },
}

/// The works in the lists of a paper that were kept without a type.
const UNTYPED_WORKS: &str =
    "FROM project_references r JOIN openalex_works w ON w.openalex_id = r.openalex_id \
     WHERE r.paper_key = ? AND json_type(w.payload, '$.type') IS NULL";

/// The works of projects that were kept without a date.
const UNDATED_WORKS: &str =
    "FROM projects p JOIN openalex_works w ON w.openalex_id = p.root_paper_key \
     WHERE json_type(w.payload, '$.publication_date') IS NULL";

pub struct OpenAlex<'a> {
    core: &'a Core,
}

async fn limits(client: &OpenAlexClient) -> Result<RateLimitBudget, CoreError> {
    let answer = client.rate_limit().await.map_err(ApiFailure::into_error)?;
    answer.map(|status| status.rate_limit).ok_or_else(|| {
        CoreError::OpenAlex("there is no OpenAlex at the configured address".to_owned())
    })
}

fn broken_off(e: JoinError) -> CoreError {
    CoreError::OpenAlex(format!("a request was broken off: {e}"))
}

impl Core {
    pub fn openalex(&self) -> OpenAlex<'_> {
        OpenAlex { core: self }
    }
}

impl OpenAlex<'_> {
    fn gate(&self) -> &BudgetGate {
        self.core.openalex_gate()
    }

    fn key(&self) -> Result<Option<Secret<String>>, CoreError> {
        self.core.credential_store().get(OPENALEX_ACCOUNT)
    }

    async fn client(&self) -> Result<OpenAlexClient, CoreError> {
        let key = self.key()?.ok_or(CoreError::NoKey)?;
        self.client_with(key).await
    }

    async fn client_with(&self, key: Secret<String>) -> Result<OpenAlexClient, CoreError> {
        let base_url = self.core.settings().get().await?.openalex_base_url;
        let pool = self.core.library()?.store.pool().clone();
        OpenAlexClient::new(&base_url, key, pool)
    }

    pub async fn status(&self) -> Result<OpenAlexStatus, CoreError> {
        let (configured, fault) = match self.key() {
            Ok(key) => (key.is_some(), None),
            Err(e) => (false, Some(e.to_string())),
        };
        let library = self.core.library()?;
        Ok(OpenAlexStatus {
            configured,
            fault,
            base_url: self.core.settings().get().await?.openalex_base_url,
            today: budget::today(library.store.pool()).await?,
            exhausted_for_seconds: self.gate().closed_for().map(|d| d.as_secs()),
            reported_reset_seconds: self.gate().reported_reset_seconds(),
        })
    }

    pub fn set_key(&self, key: &str) -> Result<(), CoreError> {
        let key = pasted_key(key, "OpenAlex")?;
        self.core.credential_store().set(OPENALEX_ACCOUNT, key)?;
        self.gate().reopen();
        Ok(())
    }

    /// What is left today for the key of the user, as OpenAlex says. Asking costs nothing.
    pub async fn budget(&self) -> Result<OpenAlexBudget, CoreError> {
        let client = self.client().await?;
        let RateLimitBudget {
            daily_budget_usd,
            daily_remaining_usd,
            resets_in_seconds,
            ..
        } = limits(&client).await?;
        Ok(OpenAlexBudget {
            daily_usd: daily_budget_usd,
            remaining_usd: daily_remaining_usd,
            resets_in_seconds,
        })
    }

    /// Asks OpenAlex whether it accepts a key, without storing it. Fails with `KeyRejected` when
    /// it does not.
    pub async fn check_key(&self, key: &str) -> Result<(), CoreError> {
        let key = pasted_key(key, "OpenAlex")?;
        let client = self.client_with(Secret::new(key.to_owned())).await?;
        limits(&client).await.map(|_| ())
    }

    pub fn clear_key(&self) -> Result<(), CoreError> {
        self.core.credential_store().delete(OPENALEX_ACCOUNT)
    }

    /// Sends a request unless the budget is spent. When the answer says it is, the gate closes
    /// for as long as the rate-limit endpoint says.
    async fn ask<T>(
        &self,
        client: &OpenAlexClient,
        request: impl Future<Output = Result<T, ApiFailure>>,
    ) -> Result<T, CoreError> {
        if self.gate().is_closed() {
            return Err(CoreError::BudgetExhausted);
        }
        let failure = match request.await {
            Ok(answer) => return Ok(answer),
            Err(failure) => failure,
        };
        if let ApiFailure::RateLimited = &failure {
            let answer = client.rate_limit().await.ok().flatten();
            self.gate().record_rate_limited(
                answer.map(|s| (s.rate_limit.is_exhausted(), s.rate_limit.resets_in_seconds)),
            );
        }
        Err(failure.into_error())
    }

    pub(crate) async fn cache(&self, works: &[Work]) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let mut tx = library.store.begin().await?;
        for work in works {
            sqlx::query(
                "INSERT INTO openalex_works (openalex_id, payload, fetched_at) VALUES (?, ?, ?) \
                 ON CONFLICT(openalex_id) DO UPDATE SET payload = excluded.payload, fetched_at = excluded.fetched_at",
            )
            .bind(work.openalex_id())
            .bind(serde_json::to_string(work)?)
            .bind(now())
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    pub(crate) async fn cached_work(&self, work_id: &str) -> Result<Option<Work>, CoreError> {
        let library = self.core.library()?;
        let payload: Option<String> =
            sqlx::query_scalar("SELECT payload FROM openalex_works WHERE openalex_id = ?")
                .bind(work_id)
                .fetch_optional(library.store.pool())
                .await?;
        Ok(payload.and_then(|p| serde_json::from_str(&p).ok()))
    }

    /// A work by id, from the cache when held, else fetched and cached. `None` when OpenAlex
    /// has no such work.
    pub(crate) async fn work(&self, work_id: &str) -> Result<Option<Work>, CoreError> {
        if let Some(work) = self.cached_work(work_id).await? {
            return Ok(Some(work));
        }
        let client = self.client().await?;
        let work = self.ask(&client, client.work(work_id)).await?;
        self.cache(work.as_slice()).await?;
        Ok(work)
    }

    /// Several works by id. Ids OpenAlex no longer has are left out.
    pub(crate) async fn works(&self, work_ids: &[String]) -> Result<Vec<Work>, CoreError> {
        let mut works = Vec::with_capacity(work_ids.len());
        let mut missing = Vec::new();
        for id in work_ids {
            match self.cached_work(id).await? {
                Some(work) => works.push(work),
                None => missing.push(id.clone()),
            }
        }
        if missing.is_empty() {
            return Ok(works);
        }
        let client = self.client().await?;
        for ids in missing.chunks(MAX_OR_VALUES_PER_FILTER) {
            let fetched = self
                .ask(&client, client.works_with("openalex", ids))
                .await?;
            self.cache(&fetched).await?;
            works.extend(fetched);
        }
        Ok(works)
    }

    /// Works by the words of their title, up to [`MAX_OR_VALUES_PER_FILTER`] phrases at once.
    pub(crate) async fn works_titled(&self, phrases: &[String]) -> Result<Vec<Work>, CoreError> {
        let client = self.client().await?;
        self.ask(&client, client.works_titled(phrases)).await
    }

    /// The ids of works with a text in their title, by an author and from some years.
    async fn works_called(
        &self,
        text: &str,
        author: &str,
        years: std::ops::RangeInclusive<i32>,
    ) -> Result<Vec<String>, CoreError> {
        let client = self.client().await?;
        self.ask(&client, client.works_called(text, author, years))
            .await
    }

    /// Up to [`MAX_OR_VALUES_PER_FILTER`] works that may turn out not to be meant, so not cached.
    async fn candidates(&self, work_ids: &[String]) -> Result<Vec<Work>, CoreError> {
        let client = self.client().await?;
        self.ask(&client, client.works_with("openalex", work_ids))
            .await
    }

    /// Phrases split, in their order, into searches [`Self::works_titled`] sends whole.
    async fn title_searches(&self, phrases: &[String]) -> Result<Vec<Vec<String>>, CoreError> {
        self.client().await?.title_searches(phrases)
    }

    /// The works that DOIs and arXiv ids stand for.
    pub(crate) async fn works_by_identifier(
        &self,
        identifiers: &[Identifier],
    ) -> Result<HashMap<Identifier, Work>, CoreError> {
        let client = self.client().await?;
        let mut found: HashMap<Identifier, Work> = HashMap::new();
        // Many DOIs fit in one request, but a filter knows a work by its main DOI only.
        if identifiers.len() > 1 {
            let dois: Vec<String> = identifiers
                .iter()
                .map(Identifier::as_doi)
                .filter(|doi| !doi.contains([',', '|']))
                .collect();
            for dois in dois.chunks(MAX_OR_VALUES_PER_FILTER) {
                let works = self.ask(&client, client.works_with("doi", dois)).await?;
                for work in works {
                    let main = work.doi.as_deref().and_then(identifier_from);
                    found.extend(main.map(|identifier| (identifier, work)));
                }
            }
        }
        let mut asked = JoinSet::new();
        for identifier in identifiers {
            if !found.contains_key(identifier) {
                let (core, identifier) = (self.core.clone(), identifier.clone());
                asked.spawn(async move {
                    let id = format!("doi:{}", identifier.as_doi());
                    let openalex = core.openalex();
                    let client = openalex.client().await?;
                    let work = openalex.ask(&client, client.work(&id)).await?;
                    Ok::<_, CoreError>(work.map(|work| (identifier, work)))
                });
            }
        }
        while let Some(answer) = asked.join_next().await {
            found.extend(answer.map_err(broken_off)??);
        }
        // Some arXiv papers are known by their page alone.
        let arxiv_ids: Vec<&String> = identifiers
            .iter()
            .filter(|identifier| !found.contains_key(*identifier))
            .filter_map(|identifier| match identifier {
                Identifier::ArxivId(id) => Some(id),
                Identifier::Doi(_) => None,
            })
            .collect();
        for ids in arxiv_ids.chunks(MAX_OR_VALUES_PER_FILTER) {
            let pages: Vec<String> = ids
                .iter()
                .map(|id| format!("http://arxiv.org/abs/{id}"))
                .collect();
            let field = "locations.landing_page_url";
            let works = self.ask(&client, client.works_with(field, &pages)).await?;
            for id in ids {
                let identifier = Identifier::ArxivId((*id).clone());
                let mut own = works
                    .iter()
                    .filter(|work| work.identifiers().contains(&identifier));
                // Two works claim some pages, and nothing tells which one the paper is.
                if let (Some(work), None) = (own.next(), own.next()) {
                    found.insert(identifier, work.clone());
                }
            }
        }
        let works: Vec<Work> = found.values().cloned().collect();
        self.cache(&works).await?;
        Ok(found)
    }

    pub(crate) async fn work_by_identifier(
        &self,
        identifier: Identifier,
    ) -> Result<Option<Work>, CoreError> {
        let mut found = self
            .works_by_identifier(std::slice::from_ref(&identifier))
            .await?;
        Ok(found.remove(&identifier))
    }

    /// The work at an address: a DOI, an arXiv id or a Work ID, plain or as a web address, or a
    /// web page that names one of the first two in its head.
    pub async fn find(&self, address: &str) -> Result<WorkSummary, CoreError> {
        let (work, name) = self.work_at(address).await?;
        work.map(|work| work.summary())
            .ok_or(CoreError::UnknownWork(name))
    }

    /// As [`Self::find`], with what the address names, also when OpenAlex has no such work.
    pub(crate) async fn work_at(&self, address: &str) -> Result<(Option<Work>, String), CoreError> {
        Ok(match identify(address).await? {
            Named::Work(id) => (self.work(&id).await?, id),
            Named::Paper(identifier) => {
                let name = identifier.as_doi();
                (self.work_by_identifier(identifier).await?, name)
            }
        })
    }

    /// Finds out which works a paper cites, as far as the services the user has keys for know.
    /// Entries found before a failure are kept, and a later call goes on from there.
    pub async fn resolve_references(&self, paper_key: &str) -> Result<ExtractionView, CoreError> {
        let _alone = self.core.resolving().lock().await;
        // Once it is known which work the paper is, OpenAlex says itself what that cites.
        drop(self.core.identifying(paper_key).lock().await);
        let library = self.core.library()?;
        let paper_key = &library.keys.read().await.now(paper_key).to_owned();
        let extraction = self.core.extraction();
        let view = extraction.view(paper_key).await?;
        if !view.needs_resolution {
            return Ok(view);
        }
        let mut bibliography = view.outputs.bibliography;
        let outcome = self.settle(paper_key, &mut bibliography).await;
        extraction
            .write_resolution(paper_key, &bibliography, &outcome)
            .await?;
        self.core
            .references()
            .apply_resolution(paper_key, &bibliography)
            .await?;
        outcome?;
        extraction.view(paper_key).await
    }

    /// Fills a project's empty list for an identified paper with the works OpenAlex says it cites,
    /// and gives the list. It stays empty when OpenAlex knows of none. Fails with `InvalidInput`
    /// when the paper is not identified.
    pub async fn list_references(
        &self,
        project_id: &str,
        paper_key: &str,
    ) -> Result<Vec<ProjectReference>, CoreError> {
        let library = self.core.library()?;
        let paper_key = &library.keys.read().await.now(paper_key).to_owned();
        if !crate::paper_key::is_work_id(paper_key) {
            return Err(CoreError::InvalidInput(format!(
                "{paper_key} is not identified, so OpenAlex cannot be asked what it cites"
            )));
        }
        let cited = match self.work(paper_key).await? {
            Some(work) => self.works(&work.referenced_work_ids()).await?,
            None => Vec::new(),
        };
        let mut tx = library.store.begin().await?;
        references::seed_works(&mut tx, project_id, paper_key, &cited).await?;
        tx.commit().await?;
        self.core.references().list(project_id, paper_key).await
    }

    async fn settle(
        &self,
        paper_key: &str,
        bibliography: &mut [Reference],
    ) -> Result<Asked, CoreError> {
        self.learn_types(paper_key).await?;
        let own = match crate::paper_key::is_work_id(paper_key) {
            true => self.work(paper_key).await?,
            false => None,
        };
        let listed = match &own {
            Some(work) => self.works(&work.referenced_work_ids()).await?,
            None => Vec::new(),
        };
        resolver::ask_openalex(self, listed, bibliography).await?;
        self.keep_found(paper_key, bibliography).await?;
        let asked = self
            .ask_semantic_scholar(paper_key, own, bibliography)
            .await?;
        self.keep_found(paper_key, bibliography).await?;
        resolver::search_titles(self, paper_key, bibliography).await?;
        Ok(asked)
    }

    /// Keeps what is found so far, for who looks while the rest is asked for.
    async fn keep_found(
        &self,
        paper_key: &str,
        bibliography: &[Reference],
    ) -> Result<(), CoreError> {
        self.core
            .extraction()
            .write_found(paper_key, bibliography)
            .await?;
        self.core
            .references()
            .apply_resolution(paper_key, bibliography)
            .await?;
        Ok(())
    }

    /// Works kept before their type was asked for are fetched again.
    async fn learn_types(&self, paper_key: &str) -> Result<(), CoreError> {
        let library = self.core.library()?;
        let untyped: Vec<String> =
            sqlx::query_scalar(AssertSqlSafe(format!("SELECT DISTINCT w.openalex_id {UNTYPED_WORKS}")))
                .bind(paper_key)
                .fetch_all(library.store.pool())
                .await?;
        if untyped.is_empty() {
            return Ok(());
        }
        let client = self.client().await?;
        for ids in untyped.chunks(MAX_OR_VALUES_PER_FILTER) {
            let works = self
                .ask(&client, client.works_with("openalex", ids))
                .await?;
            self.cache(&works).await?;
        }
        // What is left is no longer in OpenAlex, and is not asked for again.
        sqlx::query(AssertSqlSafe(format!(
            "UPDATE openalex_works SET payload = json_set(payload, '$.type', NULL) \
             WHERE openalex_id IN (SELECT w.openalex_id {UNTYPED_WORKS})"
        )))
        .bind(paper_key)
        .execute(library.store.pool())
        .await?;
        Ok(())
    }

    /// Works of projects that were kept before their date was asked for are fetched again, many
    /// with one request. Tells whether there were any. Does nothing without a key.
    pub async fn learn_dates(&self) -> Result<bool, CoreError> {
        let library = self.core.library()?;
        let undated: Vec<String> = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT DISTINCT w.openalex_id {UNDATED_WORKS}"
        )))
        .fetch_all(library.store.pool())
        .await?;
        if undated.is_empty() || self.key()?.is_none() {
            return Ok(false);
        }
        let client = self.client().await?;
        for ids in undated.chunks(MAX_OR_VALUES_PER_FILTER) {
            let works = self
                .ask(&client, client.works_with("openalex", ids))
                .await?;
            self.cache(&works).await?;
        }
        // What is left is no longer in OpenAlex, and is not asked for again.
        sqlx::query(AssertSqlSafe(format!(
            "UPDATE openalex_works SET payload = json_set(payload, '$.publication_date', NULL) \
             WHERE openalex_id IN (SELECT w.openalex_id {UNDATED_WORKS})"
        )))
        .execute(library.store.pool())
        .await?;
        Ok(true)
    }

    pub(crate) async fn has_untyped_works(&self, paper_key: &str) -> Result<bool, CoreError> {
        let library = self.core.library()?;
        Ok(
            sqlx::query_scalar(AssertSqlSafe(format!("SELECT EXISTS (SELECT 1 {UNTYPED_WORKS})")))
                .bind(paper_key)
                .fetch_one(library.store.pool())
                .await?,
        )
    }

    async fn ask_semantic_scholar(
        &self,
        paper_key: &str,
        own: Option<Work>,
        bibliography: &mut [Reference],
    ) -> Result<Asked, CoreError> {
        let Some(key) = self.core.credentials().semantic_scholar_key()? else {
            return Ok(Asked::OpenAlex);
        };
        if let Some(identifier) = self.identifier_of(paper_key, own).await? {
            let mut others = Vec::new();
            for other in self.core.extraction().not_asked_of_semantic_scholar().await? {
                let work = self.cached_work(&other).await?;
                others.extend(self.identifier_of(&other, work).await?);
            }
            let listed = self
                .core
                .semantic_scholar_references(&key, &identifier, &others)
                .await?;
            resolver::use_semantic_scholar(self, listed, bibliography).await?;
            self.core.forget_semantic_scholar_list(&identifier).await?;
        }
        Ok(Asked::SemanticScholarToo)
    }

    /// `own` is the paper in OpenAlex.
    async fn identifier_of(
        &self,
        paper_key: &str,
        own: Option<Work>,
    ) -> Result<Option<Identifier>, CoreError> {
        Ok(match own {
            Some(work) => work.identifiers().into_iter().next(),
            None => self
                .core
                .papers()
                .get(paper_key)
                .await?
                .and_then(|paper| paper.identity.identifier()),
        })
    }

    /// Every provisional paper is looked up, and promoted when it is found, until OpenAlex can no
    /// longer be asked.
    pub async fn promote_pending(&self) -> Result<Vec<PromotionOutcome>, CoreError> {
        let mut outcomes = Vec::new();
        for paper in self.core.papers().list().await? {
            if !crate::paper_key::is_provisional(&paper.paper_key)
                || self.core.is_unfinished(&paper.paper_key).await?
            {
                continue;
            }
            match self.identify(&paper.paper_key).await {
                Ok(outcome) => outcomes.push(outcome),
                // Without asking OpenAlex the next one can still be known to arXiv.
                Err(CoreError::BudgetExhausted | CoreError::NoKey) => {}
                Err(
                    CoreError::Credential(_)
                    | CoreError::KeyRejected(_)
                    | CoreError::Network(_),
                ) => break,
                Err(_) => {}
            }
        }
        Ok(outcomes)
    }

    /// Finds out which work a held paper is and gives it the key of that work. A project just
    /// started for the paper makes way for the one the work already has.
    pub async fn resolve_held_paper(&self, paper_key: &str) -> Result<PromotionOutcome, CoreError> {
        let started = self.core.projects().rooted_at(paper_key).await?;
        let outcome = self.identify(paper_key).await?;
        if matches!(outcome, PromotionOutcome::Promoted { .. }) {
            self.core.projects().make_way(&started).await?;
        }
        Ok(outcome)
    }

    async fn identify(&self, paper_key: &str) -> Result<PromotionOutcome, CoreError> {
        let library = self.core.library()?;
        let identifying = self.core.identifying(paper_key);
        let _once = identifying.lock().await;
        let paper_key = &library.keys.read().await.now(paper_key).to_owned();
        if crate::paper_key::is_work_id(paper_key) {
            return Ok(PromotionOutcome::AlreadyResolved {
                paper_key: paper_key.to_owned(),
            });
        }
        let paper = self
            .core
            .papers()
            .get(paper_key)
            .await?
            .ok_or_else(|| CoreError::InvalidInput(format!("no held paper {paper_key}")))?;
        let stored = paper.identity.identifier();
        let has_identifier = stored.is_some();
        let by_identifier = match stored {
            Some(identifier) => self.work_by_identifier(identifier).await,
            None => Ok(None),
        };
        let work = match by_identifier {
            Ok(Some(work)) => work,
            nothing => {
                let lines = self.core.pdf().text_lines(paper_key, 1).await?;
                let page = TitlePage::new(lines);
                let found = match nothing {
                    Ok(_) => self.work_on(&paper, &page).await,
                    failed => failed,
                };
                match found {
                    Ok(Some(work)) => work,
                    nothing => {
                        let paper_key = paper_key.to_owned();
                        if self.describe_by_arxiv(&paper, &page).await? {
                            return Ok(PromotionOutcome::Described { paper_key });
                        }
                        nothing?;
                        return Ok(match page.is_blank() && !has_identifier {
                            true => PromotionOutcome::NoIdentity { paper_key },
                            false => PromotionOutcome::NotFound { paper_key },
                        });
                    }
                }
            }
        };
        self.core.papers().promote(paper_key, &work, None).await?;
        Ok(PromotionOutcome::Promoted {
            from: paper_key.to_owned(),
            to: work.openalex_id().to_owned(),
            work: work.summary(),
        })
    }

    async fn work_on(
        &self,
        paper: &LocalPaper,
        page: &TitlePage,
    ) -> Result<Option<Work>, CoreError> {
        match self.stamped_work(paper, page).await? {
            Some(work) => Ok(Some(work)),
            None => self.titled_work(&paper.paper_key, page).await,
        }
    }

    /// Whether arXiv knew the paper by an id that a work would be found by too. When arXiv cannot
    /// be reached it is asked again with the next attempt.
    async fn describe_by_arxiv(
        &self,
        paper: &LocalPaper,
        page: &TitlePage,
    ) -> Result<bool, CoreError> {
        if !paper.identity.authors.is_empty() {
            return Ok(false);
        }
        let stored = paper.identity.arxiv_id.clone();
        let stamp = page.stamp().and_then(arxiv_id);
        let file_name = paper.identity.title.as_deref().and_then(arxiv_id_from);
        let is_stored = stored.is_some();
        let is_stamped = stamp.is_some();
        let Some(id) = stored.or(stamp).or(file_name) else {
            return Ok(false);
        };
        let Ok(Some(identity)) = identity_of(&id).await else {
            return Ok(false);
        };
        let is_it = is_stored || page.is_described(&identity, is_stamped);
        if is_it {
            let papers = self.core.papers();
            papers.describe(&paper.paper_key, &identity).await?;
        }
        Ok(is_it)
    }

    /// Looks up again which work the PDF of a paper says it is, however often that was done, and else
    /// asks anew for the work the paper is known as.
    pub(crate) async fn detect(&self, paper_key: &str) -> Result<Option<Work>, CoreError> {
        let papers = self.core.papers();
        let paper = papers.require(paper_key).await?;
        if let Some(identifier) = papers.stored_identity(paper_key).await?.identifier() {
            let work = self.work_by_identifier(identifier).await?;
            if work.is_some() {
                return Ok(work);
            }
        }
        let page = TitlePage::new(self.core.pdf().text_lines(paper_key, 1).await?);
        let mut found = self.stamped_work(&paper, &page).await?;
        if found.is_none() {
            found = page.search(self).await?;
        }
        if found.is_none() && crate::paper_key::is_work_id(paper_key) {
            let client = self.client().await?;
            found = self.ask(&client, client.work(paper_key)).await?;
        }
        Ok(found)
    }

    /// The work at the arXiv id that is the name of the file or is stamped on the first page, when
    /// the page shows the paper to be that work.
    async fn stamped_work(
        &self,
        paper: &LocalPaper,
        page: &TitlePage,
    ) -> Result<Option<Work>, CoreError> {
        // Until a paper is identified its title is the name of its file.
        let file_name = paper.identity.title.as_deref().and_then(arxiv_id_from);
        let file_name = file_name.map(Identifier::ArxivId);
        let stamp = page.stamp();
        if let Some(identifier) = file_name.filter(|name| stamp.as_ref() != Some(name)) {
            let work = self.work_by_identifier(identifier).await?;
            if let Some(work) = work.filter(|work| page.is_of(work)) {
                return Ok(Some(work));
            }
        }
        if let Some(identifier) = stamp {
            let work = self.work_by_identifier(identifier).await?;
            if let Some(work) = work.filter(|work| page.is_stamped_as(work)) {
                return Ok(Some(work));
            }
        }
        Ok(None)
    }

    /// The work with the title that the first page prints. The search is done once for a paper.
    async fn titled_work(
        &self,
        paper_key: &str,
        page: &TitlePage,
    ) -> Result<Option<Work>, CoreError> {
        // A scan has words to search for as soon as its first page is read.
        if page.is_blank() {
            return Ok(None);
        }
        let library = self.core.library()?;
        let is_searched: bool =
            sqlx::query_scalar("SELECT is_searched FROM local_papers WHERE paper_key = ?")
                .bind(paper_key)
                .fetch_one(library.store.pool())
                .await?;
        if is_searched {
            return Ok(None);
        }
        let found = page.search(self).await?;
        self.cache(found.as_slice()).await?;
        sqlx::query("UPDATE local_papers SET is_searched = 1 WHERE paper_key = ?")
            .bind(paper_key)
            .execute(library.store.pool())
            .await?;
        Ok(found)
    }
}

pub use budget::CostClass as OpenAlexCostClass;
pub use search::{CalledWork, FoundVenue, FoundWork, WorkQuery, WorkSearch};
