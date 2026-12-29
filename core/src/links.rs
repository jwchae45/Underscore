//! Where the code and the site of a paper on arXiv are, as far as its authors say so.

use crate::error::CoreError;
use crate::facade::Core;
use crate::identifiers::{identifier_from, Identifier};
use crate::util::now;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::time::Duration;
use tokio::sync::Mutex;
use url::Url;

/// An arXiv id and a repository on GitHub on each line, see `repositories-LICENSE.txt`. It ends in
/// July 2025, when Papers with Code did.
const REPOSITORIES: &[u8] = include_bytes!("../assets/repositories.txt.z");

const ARXIV: &str = "https://export.arxiv.org/api/query";
/// arXiv asks for no more than one request in three seconds.
const BETWEEN_REQUESTS: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const PAPERS_A_REQUEST: usize = 100;
/// Authors add their code later. Then a paper is asked for again.
const KEPT_DAYS: i64 = 30;

/// Held while arXiv is asked and for the pause after it.
static TURN: Mutex<()> = Mutex::const_new(());

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct PaperLinks {
    /// On GitHub.
    pub repository: Option<String>,
    pub site: Option<String>,
}

impl PaperLinks {
    fn is_empty(&self) -> bool {
        self.repository.is_none() && self.site.is_none()
    }
}

#[derive(Deserialize)]
struct Feed {
    #[serde(default, rename = "entry")]
    entries: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    comment: String,
}

pub struct Links<'a> {
    core: &'a Core,
}

impl Core {
    pub fn links(&self) -> Links<'_> {
        Links { core: self }
    }
}

impl Links<'_> {
    pub async fn of_paper(&self, paper_key: &str) -> Result<PaperLinks, CoreError> {
        let paper = self.core.papers().get(paper_key).await?;
        let named = paper.and_then(|paper| paper.identity.arxiv_id);
        let id = match named {
            Some(id) => Some(id),
            None => self.arxiv_id_of_work(Some(paper_key)).await?,
        };
        let Some(id) = id else {
            return Ok(PaperLinks::default());
        };
        let found = self.of([id.clone()].into()).await?;
        Ok(found.get(&id).cloned().unwrap_or_default())
    }

    /// Those of the references that have any, by the id of the reference.
    pub async fn of_references(
        &self,
        project_id: &str,
        paper_key: &str,
    ) -> Result<HashMap<String, PaperLinks>, CoreError> {
        let references = self.core.references().list(project_id, paper_key).await?;
        let mut papers = Vec::new();
        for reference in references {
            let named = [&reference.doi, &reference.url].into_iter().flatten();
            let id = match named
                .filter_map(|text| identifier_from(text))
                .find_map(arxiv_id)
            {
                Some(id) => Some(id),
                None => {
                    self.arxiv_id_of_work(reference.openalex_id.as_deref())
                        .await?
                }
            };
            papers.extend(id.map(|id| (reference.id, id)));
        }
        let found = self
            .of(papers.iter().map(|(_, id)| id.clone()).collect())
            .await?;
        let links = papers.into_iter().filter_map(|(reference, id)| {
            let links = found.get(&id).filter(|links| !links.is_empty())?;
            Some((reference, links.clone()))
        });
        Ok(links.collect())
    }

    async fn arxiv_id_of_work(&self, work_id: Option<&str>) -> Result<Option<String>, CoreError> {
        let Some(work_id) = work_id else {
            return Ok(None);
        };
        let work = self.core.openalex().cached_work(work_id).await?;
        Ok(work.and_then(|work| work.identifiers().into_iter().find_map(arxiv_id)))
    }

    /// When arXiv cannot be reached, only what comes with the app is known.
    async fn of(&self, ids: BTreeSet<String>) -> Result<HashMap<String, PaperLinks>, CoreError> {
        let library = self.core.library()?;
        let pool = library.store.pool();
        let mut found = HashMap::new();
        for row in sqlx::query(
            "SELECT arxiv_id, repository, site FROM paper_links \
             WHERE julianday('now') - julianday(asked_at) < ?",
        )
        .bind(KEPT_DAYS)
        .fetch_all(pool)
        .await?
        {
            let id: String = row.try_get("arxiv_id")?;
            if ids.contains(&id) {
                let (repository, site) = (row.try_get("repository")?, row.try_get("site")?);
                found.insert(id, PaperLinks { repository, site });
            }
        }
        let unknown: BTreeSet<String> = ids
            .into_iter()
            .filter(|id| !found.contains_key(id))
            .collect();
        if unknown.is_empty() {
            return Ok(found);
        }
        let wanted = unknown.clone();
        let official = tokio::task::spawn_blocking(move || official_repositories(&wanted));
        let mut official = official.await.map_err(|e| CoreError::Io(e.to_string()))?;
        let unknown: Vec<String> = unknown.into_iter().collect();
        for ids in unknown.chunks(PAPERS_A_REQUEST) {
            let told = ask_arxiv(ids).await;
            for id in ids {
                let own = told.as_ref().ok().and_then(|told| told.get(id)).cloned();
                let own = own.unwrap_or_default();
                let links = PaperLinks {
                    repository: own.repository.or_else(|| official.remove(id)),
                    site: own.site,
                };
                if told.is_ok() {
                    sqlx::query(
                        "INSERT OR REPLACE INTO paper_links (arxiv_id, repository, site, asked_at) \
                         VALUES (?, ?, ?, ?)",
                    )
                    .bind(id)
                    .bind(&links.repository)
                    .bind(&links.site)
                    .bind(now())
                    .execute(pool)
                    .await?;
                }
                found.insert(id.clone(), links);
            }
        }
        Ok(found)
    }
}

fn arxiv_id(identifier: Identifier) -> Option<String> {
    match identifier {
        Identifier::ArxivId(id) => Some(id),
        Identifier::Doi(_) => None,
    }
}

fn official_repositories(ids: &BTreeSet<String>) -> HashMap<String, String> {
    let mut lines = String::new();
    if flate2::read::ZlibDecoder::new(REPOSITORIES)
        .read_to_string(&mut lines)
        .is_err()
    {
        return HashMap::new();
    }
    lines
        .lines()
        .filter_map(|line| line.split_once(' '))
        .filter(|(id, _)| ids.contains(*id))
        .map(|(id, name)| (id.to_owned(), format!("https://github.com/{name}")))
        .collect()
}

/// What the abstracts and the comments of papers name, by the arXiv ids.
async fn ask_arxiv(ids: &[String]) -> Result<HashMap<String, PaperLinks>, CoreError> {
    let unreachable = |e: reqwest::Error| {
        CoreError::Network(format!("arXiv did not answer: {}", e.without_url()))
    };
    let turn = TURN.lock().await;
    let most = PAPERS_A_REQUEST.to_string();
    let url = Url::parse_with_params(ARXIV, [("id_list", ids.join(",")), ("max_results", most)])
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
    let named = |entry: Entry| {
        let id = identifier_from(&entry.id).and_then(arxiv_id)?;
        Some((
            id,
            named_in(&format!("{} {}", entry.summary, entry.comment)),
        ))
    };
    Ok(feed.entries.into_iter().filter_map(named).collect())
}

/// The one repository and the one other address in a text. Of several nothing says which is meant.
fn named_in(text: &str) -> PaperLinks {
    let (mut repositories, mut sites) = (BTreeSet::new(), BTreeSet::new());
    for (at, _) in text.match_indices("http") {
        let ends = |c: char| c.is_whitespace() || "<>{}\"".contains(c);
        let address = text[at..].split(ends).next().unwrap_or_default();
        let address = address.trim_end_matches(|c: char| ".,;:!?)]'".contains(c));
        let Ok(url) = Url::parse(address) else {
            continue;
        };
        let host = url
            .host_str()
            .unwrap_or_default()
            .trim_start_matches("www.");
        let mut path = url.path().split('/').filter(|part| !part.is_empty());
        match (host, path.next(), path.next()) {
            ("" | "arxiv.org" | "doi.org" | "dx.doi.org", ..) => {}
            ("github.com", Some(owner), Some(name)) => {
                let name = name.trim_end_matches(".git");
                repositories.insert(format!("https://github.com/{owner}/{name}"));
            }
            _ => {
                sites.insert(url.to_string());
            }
        }
    }
    let only = |mut found: BTreeSet<String>| found.pop_first().filter(|_| found.is_empty());
    PaperLinks {
        repository: only(repositories),
        site: only(sites),
    }
}
