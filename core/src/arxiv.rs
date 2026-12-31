//! What arXiv says of its papers, and its PDFs. Neither takes a key.

use crate::address::{identify, Named};
use crate::error::CoreError;
use crate::facade::Core;
use crate::identifiers::{arxiv_id_from, identifier_from, Identifier};
use crate::oa::discovery::OaCandidate;
use crate::oa::fetcher;
use crate::openalex::model::WorkSummary;
use crate::papers::{LocalPaper, PaperIdentity};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::Mutex;
use url::Url;

const API: &str = "https://export.arxiv.org/api/query";
const PDFS: &str = "https://export.arxiv.org/pdf/";
/// arXiv asks for no more than one request in three seconds.
const BETWEEN_REQUESTS: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub(crate) const PAPERS_A_REQUEST: usize = 100;

/// Held while arXiv is asked and for the pause after it.
static TURN: Mutex<()> = Mutex::const_new(());

#[derive(Deserialize)]
struct Feed {
    #[serde(default, rename = "entry")]
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
struct Author {
    name: String,
}

#[derive(Deserialize)]
pub(crate) struct Entry {
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    published: String,
    #[serde(default, rename = "author")]
    authors: Vec<Author>,
    #[serde(default)]
    pub(crate) summary: String,
    #[serde(default)]
    pub(crate) comment: String,
}

/// What an address stands for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FoundPaper {
    Work {
        work: WorkSummary,
    },
    /// OpenAlex does not know the paper or cannot be asked.
    Arxiv {
        paper: PaperIdentity,
    },
}

pub(crate) fn arxiv_id(identifier: Identifier) -> Option<String> {
    match identifier {
        Identifier::ArxivId(id) => Some(id),
        Identifier::Doi(_) => None,
    }
}

/// The papers that arXiv has of up to [`PAPERS_A_REQUEST`], by their ids.
pub(crate) async fn entries(ids: &[String]) -> Result<HashMap<String, Entry>, CoreError> {
    let unreachable = |e: reqwest::Error| {
        CoreError::Network(format!("arXiv did not answer: {}", e.without_url()))
    };
    let turn = TURN.lock().await;
    let most = PAPERS_A_REQUEST.to_string();
    // A development seam: a stand-in for arXiv. Release builds ignore it.
    let stand_in = std::env::var("UNDERSCORE_ARXIV_URL").ok();
    let api = stand_in.filter(|_| cfg!(debug_assertions));
    let api = api.as_deref().unwrap_or(API);
    let url = Url::parse_with_params(api, [("id_list", ids.join(",")), ("max_results", most)])
        .map_err(|e| CoreError::Network(e.to_string()))?;
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .map_err(unreachable)?;
    let answer = client.get(url).send().await;
    tokio::spawn(async move {
        tokio::time::sleep(BETWEEN_REQUESTS).await;
        drop(turn);
    });
    let answer = answer.and_then(|answer| answer.error_for_status());
    let feed = answer
        .map_err(unreachable)?
        .text()
        .await
        .map_err(unreachable)?;
    let feed: Feed = quick_xml::de::from_str(&feed)
        .map_err(|e| CoreError::Network(format!("arXiv answered something else: {e}")))?;
    let named = |entry: Entry| Some((identifier_from(&entry.id).and_then(arxiv_id)?, entry));
    Ok(feed.entries.into_iter().filter_map(named).collect())
}

/// What arXiv knows a paper by. None when it has no such paper.
pub(crate) async fn identity_of(id: &str) -> Result<Option<PaperIdentity>, CoreError> {
    let entry = entries(&[id.to_owned()]).await?.remove(id);
    Ok(entry.map(|entry| PaperIdentity {
        arxiv_id: Some(id.to_owned()),
        title: Some(entry.title.split_whitespace().collect::<Vec<_>>().join(" ")),
        authors: entry.authors.into_iter().map(|a| a.name).collect(),
        year: entry.published.get(..4).and_then(|year| year.parse().ok()),
        ..PaperIdentity::default()
    }))
}

pub struct Arxiv<'a> {
    core: &'a Core,
}

impl Core {
    pub fn arxiv(&self) -> Arxiv<'_> {
        Arxiv { core: self }
    }
}

impl Arxiv<'_> {
    /// The paper at an address, see [`crate::openalex::OpenAlex::find`]. One on arXiv is found
    /// without OpenAlex too.
    pub async fn paper_at(&self, address: &str) -> Result<FoundPaper, CoreError> {
        let openalex = self.core.openalex();
        let id = match identify(address).await? {
            Named::Work(id) => {
                let work = openalex.find(&id).await?;
                return Ok(FoundPaper::Work { work });
            }
            Named::Paper(Identifier::Doi(doi)) => {
                let work = openalex.find(&doi).await?;
                return Ok(FoundPaper::Work { work });
            }
            Named::Paper(Identifier::ArxivId(id)) => id,
        };
        let why = match openalex.find(&id).await {
            Ok(work) => return Ok(FoundPaper::Work { work }),
            Err(why) => why,
        };
        match identity_of(&id).await? {
            Some(paper) => Ok(FoundPaper::Arxiv { paper }),
            None => Err(why),
        }
    }

    /// Brings the PDF of a paper into the folder, unless it is there. OpenAlex is asked for the
    /// work with the other provisional papers.
    pub async fn fetch(&self, id: &str) -> Result<LocalPaper, CoreError> {
        let id = arxiv_id_from(id)
            .ok_or_else(|| CoreError::InvalidInput(format!("{id} is no arXiv id")))?;
        let papers = self.core.papers();
        for paper in papers.list().await? {
            if paper.identity.arxiv_id.as_ref() == Some(&id) && papers.is_held(&paper.paper_key)? {
                return Ok(paper);
            }
        }
        let identity = identity_of(&id).await?;
        let identity = identity.ok_or_else(|| CoreError::UnknownWork(id.clone()))?;
        let url = Url::parse(&format!("{PDFS}{id}"))
            .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
        let pdf = fetcher::fetch(&[OaCandidate { url, license: None }]).await;
        let pdf = pdf.map_err(|why| {
            CoreError::Network(why.map_or_else(String::new, |failure| failure.reason))
        })?;
        papers.keep_fetched(pdf.bytes, &pdf.sha256, &identity).await
    }
}
