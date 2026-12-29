//! Only locations OpenAlex marks open access may be fetched, best-OA first; arXiv URLs are
//! rewritten to the programmatic host arXiv asks automated clients to use.

use super::NoOaReason;
use crate::identifiers::is_within;
use crate::openalex::model::{Location, Work};
use url::Url;

const ARXIV_DOMAIN: &str = "arxiv.org";
const ARXIV_PROGRAMMATIC_HOST: &str = "export.arxiv.org";

fn is_arxiv(url: &Url) -> bool {
    url.host_str()
        .is_some_and(|host| is_within(host, ARXIV_DOMAIN))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tier {
    BestOa,
    Arxiv,
    PubMedCentral,
    Repository,
    Publisher,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OaCandidate {
    pub url: Url,
    pub license: Option<String>,
}

pub(crate) fn to_programmatic_host(mut url: Url) -> Url {
    if is_arxiv(&url) {
        // Fails only for URLs that cannot have a host, and this one has.
        let _ = url.set_host(Some(ARXIV_PROGRAMMATIC_HOST));
    }
    url
}

fn tier_of(location: &Location, url: &Url) -> Tier {
    if is_arxiv(url) {
        return Tier::Arxiv;
    }
    let source = location.source.as_ref();
    let name = source
        .and_then(|s| s.display_name.as_deref())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name.contains("pubmed central") {
        return Tier::PubMedCentral;
    }
    match source.and_then(|s| s.source_type.as_deref()) {
        Some("repository") => Tier::Repository,
        _ => Tier::Publisher,
    }
}

/// Where a work's PDF may be fetched from, in the order to try.
pub fn candidates(work: &Work) -> Result<Vec<OaCandidate>, NoOaReason> {
    if !work.open_access.is_oa {
        return Err(NoOaReason::WorkIsClosed);
    }
    let best = work.best_oa_location.iter().map(|location| (true, location));
    let others = work.locations.iter().map(|location| (false, location));
    let mut ranked: Vec<(Tier, OaCandidate)> = best
        .chain(others)
        .filter(|(_, location)| location.is_oa)
        .filter_map(|(is_best, location)| {
            let url = Url::parse(location.pdf_url.as_deref()?).ok()?;
            let tier = if is_best {
                Tier::BestOa
            } else {
                tier_of(location, &url)
            };
            let candidate = OaCandidate {
                url: to_programmatic_host(url),
                license: location.license.clone(),
            };
            Some((tier, candidate))
        })
        .collect();
    ranked.sort_by_key(|(tier, _)| *tier);
    let mut candidates: Vec<OaCandidate> = Vec::new();
    for (_, candidate) in ranked {
        if !candidates.iter().any(|known| known.url == candidate.url) {
            candidates.push(candidate);
        }
    }
    if candidates.is_empty() {
        return Err(NoOaReason::NoOaLocationCarriesAPdfUrl);
    }
    Ok(candidates)
}
