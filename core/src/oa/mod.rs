//! One open-access PDF fetched on the user's gesture.

pub mod discovery;
pub(crate) mod fetcher;

use crate::error::CoreError;
use crate::facade::Core;
use crate::papers::PaperIdentity;
use crate::util::now;
use serde::{Deserialize, Serialize};
use sqlx::{AssertSqlSafe, Row};

pub use fetcher::{Failure, FailureKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Done,
    NoOa,
    Error,
}

impl JobStatus {
    fn as_str(self) -> &'static str {
        match self {
            JobStatus::Done => "done",
            JobStatus::NoOa => "no_oa",
            JobStatus::Error => "error",
        }
    }

    fn parse(value: &str) -> Result<JobStatus, CoreError> {
        [JobStatus::Done, JobStatus::NoOa, JobStatus::Error]
            .into_iter()
            .find(|status| status.as_str() == value)
            .ok_or_else(|| CoreError::Store(format!("unknown download status {value:?}")))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoOaReason {
    WorkIsClosed,
    NoOaLocationCarriesAPdfUrl,
}

impl NoOaReason {
    fn token(self) -> &'static str {
        match self {
            NoOaReason::WorkIsClosed => "work_is_closed",
            NoOaReason::NoOaLocationCarriesAPdfUrl => "no_oa_location_carries_a_pdf_url",
        }
    }

    fn parse(token: &str) -> Option<NoOaReason> {
        [
            NoOaReason::WorkIsClosed,
            NoOaReason::NoOaLocationCarriesAPdfUrl,
        ]
        .into_iter()
        .find(|r| r.token() == token)
    }
}

/// How the last download of a paper ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadJob {
    pub paper_key: String,
    pub status: JobStatus,
    /// The host that delivered the bytes, never a URL.
    pub source: Option<String>,
    pub last_error: Option<String>,
    pub no_oa_reason: Option<NoOaReason>,
    pub delivered_license: Option<String>,
    pub pdf_sha256: Option<String>,
    pub updated_at: String,
}

impl DownloadJob {
    fn ended(paper_key: &str, status: JobStatus) -> DownloadJob {
        DownloadJob {
            paper_key: paper_key.to_owned(),
            status,
            source: None,
            last_error: None,
            no_oa_reason: None,
            delivered_license: None,
            pdf_sha256: None,
            updated_at: now(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FetchPlan {
    AlreadyHeld,
    InFlight,
    Fetch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FetchOutcome {
    AlreadyHeld,
    InFlight,
    Fetched {
        job: DownloadJob,
    },
    NoOa {
        job: DownloadJob,
        reason: NoOaReason,
    },
    Failed {
        job: DownloadJob,
        why: Option<Failure>,
    },
}

const COLUMNS: &str = "paper_key, status, source, last_error, no_oa_reason, delivered_license, pdf_sha256, updated_at";

fn job_from(row: &sqlx::sqlite::SqliteRow) -> Result<DownloadJob, CoreError> {
    Ok(DownloadJob {
        paper_key: row.try_get("paper_key")?,
        status: JobStatus::parse(row.try_get("status")?)?,
        source: row.try_get("source")?,
        last_error: row.try_get("last_error")?,
        no_oa_reason: row
            .try_get::<Option<String>, _>("no_oa_reason")?
            .as_deref()
            .and_then(NoOaReason::parse),
        delivered_license: row.try_get("delivered_license")?,
        pdf_sha256: row.try_get("pdf_sha256")?,
        updated_at: row.try_get("updated_at")?,
    })
}

/// Keeps a paper marked as being downloaded until dropped.
struct Downloading<'a> {
    core: &'a Core,
    paper_key: &'a str,
}

impl<'a> Downloading<'a> {
    fn begin(core: &'a Core, paper_key: &'a str) -> Option<Downloading<'a>> {
        let is_first = core.downloading().insert(paper_key.to_owned());
        is_first.then_some(Downloading { core, paper_key })
    }
}

impl Drop for Downloading<'_> {
    fn drop(&mut self) {
        self.core.downloading().remove(self.paper_key);
    }
}

pub struct Fetch<'a> {
    core: &'a Core,
}

impl Core {
    pub fn fetch(&self) -> Fetch<'_> {
        Fetch { core: self }
    }
}

impl Fetch<'_> {
    pub async fn job(&self, paper_key: &str) -> Result<Option<DownloadJob>, CoreError> {
        let library = self.core.library()?;
        let row = sqlx::query(AssertSqlSafe(format!(
            "SELECT {COLUMNS} FROM download_jobs WHERE paper_key = ?"
        )))
        .bind(paper_key)
        .fetch_optional(library.store.pool())
        .await?;
        row.as_ref().map(job_from).transpose()
    }

    async fn write_job(&self, job: &DownloadJob) -> Result<(), CoreError> {
        let library = self.core.library()?;
        sqlx::query(AssertSqlSafe(format!(
            "INSERT OR REPLACE INTO download_jobs ({COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
        )))
        .bind(&job.paper_key)
        .bind(job.status.as_str())
        .bind(&job.source)
        .bind(&job.last_error)
        .bind(job.no_oa_reason.map(|r| r.token()))
        .bind(&job.delivered_license)
        .bind(&job.pdf_sha256)
        .bind(&job.updated_at)
        .execute(library.store.pool())
        .await?;
        Ok(())
    }

    pub fn plan(&self, paper_key: &str) -> Result<FetchPlan, CoreError> {
        if !crate::paper_key::is_work_id(paper_key) {
            return Err(CoreError::InvalidInput(format!(
                "{paper_key} has not been resolved to an OpenAlex Work ID, so OpenAlex names no open-access location to fetch"
            )));
        }
        Ok(if self.core.papers().is_held(paper_key)? {
            FetchPlan::AlreadyHeld
        } else if self.core.downloading().contains(paper_key) {
            FetchPlan::InFlight
        } else {
            FetchPlan::Fetch
        })
    }

    /// Fetches one work's PDF from its best open-access location into the papers folder.
    pub async fn fetch_reference(&self, paper_key: &str) -> Result<FetchOutcome, CoreError> {
        if self.plan(paper_key)? == FetchPlan::AlreadyHeld {
            return Ok(FetchOutcome::AlreadyHeld);
        }
        let Some(_downloading) = Downloading::begin(self.core, paper_key) else {
            return Ok(FetchOutcome::InFlight);
        };
        let work = self.core.openalex().work(paper_key).await?;
        let work = work.ok_or_else(|| CoreError::UnknownWork(paper_key.to_owned()))?;
        let candidates = match discovery::candidates(&work) {
            Ok(candidates) => candidates,
            Err(reason) => {
                let job = DownloadJob {
                    no_oa_reason: Some(reason),
                    ..DownloadJob::ended(paper_key, JobStatus::NoOa)
                };
                self.write_job(&job).await?;
                return Ok(FetchOutcome::NoOa { job, reason });
            }
        };
        let delivered = match fetcher::fetch(&candidates).await {
            Ok(delivered) => delivered,
            Err(why) => {
                let job = DownloadJob {
                    last_error: why.as_ref().map(|why| why.reason.clone()),
                    ..DownloadJob::ended(paper_key, JobStatus::Error)
                };
                self.write_job(&job).await?;
                return Ok(FetchOutcome::Failed { job, why });
            }
        };
        let layout = self.core.papers().layout()?;
        let key = paper_key.to_owned();
        let bytes = delivered.bytes;
        tokio::task::spawn_blocking(move || layout.write_pdf(&key, &bytes))
            .await
            .map_err(|e| CoreError::Io(e.to_string()))??;
        self.core
            .papers()
            .record(
                paper_key,
                false,
                &delivered.sha256,
                &PaperIdentity::from(&work),
            )
            .await?;
        let job = DownloadJob {
            source: Some(delivered.source),
            delivered_license: delivered.license,
            pdf_sha256: Some(delivered.sha256),
            ..DownloadJob::ended(paper_key, JobStatus::Done)
        };
        self.write_job(&job).await?;
        Ok(FetchOutcome::Fetched { job })
    }
}
