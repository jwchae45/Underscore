//! DOIs, arXiv ids and OpenAlex Work IDs in any common spelling, normalised to the form the
//! lookups use.

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Identifier {
    Doi(String),
    ArxivId(String),
}

/// Every arXiv paper has a DOI of this form.
const ARXIV_DOI_PREFIX: &str = "10.48550/arxiv.";

impl Identifier {
    pub fn as_doi(&self) -> String {
        match self {
            Identifier::Doi(doi) => doi.clone(),
            Identifier::ArxivId(id) => format!("{ARXIV_DOI_PREFIX}{id}"),
        }
    }
}

fn strip_prefix_ci<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    let head = input.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &input[prefix.len()..])
}

fn strip_any_prefix<'a>(input: &'a str, prefixes: &[&str]) -> &'a str {
    prefixes
        .iter()
        .find_map(|prefix| strip_prefix_ci(input, prefix))
        .unwrap_or(input)
        .trim()
}

/// Whether a host is a domain or one of its subdomains.
pub(crate) fn is_within(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain)
        .is_some_and(|subdomain| subdomain.is_empty() || subdomain.ends_with('.'))
}

/// The path of an address at a domain, written with or without its scheme.
fn path_at(domain: &str, address: &str) -> Option<String> {
    let (host, path) =
        strip_any_prefix(address, &["https://", "http://"]).split_once('/')?;
    // The fragment stays: a DOI may end in a number sign.
    let path = path.split('?').next().unwrap_or(path);
    is_within(&host.to_ascii_lowercase(), domain)
        .then(|| percent_decode_str(path).decode_utf8_lossy().into_owned())
}

/// `2401.01234v2[cs.SE]` -> `2401.01234`: the category bracket and the version go.
fn strip_arxiv_decorations(id: &str) -> &str {
    let id = match id.split_once('[') {
        Some((head, _)) => head.trim(),
        None => id,
    };
    let Some(v) = id.rfind('v') else { return id };
    let digits = &id[v + 1..];
    let preceded_by_digit = id[..v]
        .chars()
        .next_back()
        .is_some_and(|c| c.is_ascii_digit());
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && preceded_by_digit {
        &id[..v]
    } else {
        id
    }
}

fn is_new_style_arxiv(id: &str) -> bool {
    let Some((yymm, number)) = id.split_once('.') else {
        return false;
    };
    yymm.len() == 4
        && yymm.bytes().all(|b| b.is_ascii_digit())
        && matches!(number.len(), 4 | 5)
        && number.bytes().all(|b| b.is_ascii_digit())
}

fn is_old_style_arxiv(id: &str) -> bool {
    let Some((archive, number)) = id.split_once('/') else {
        return false;
    };
    !archive.is_empty()
        && archive
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        && archive.bytes().any(|b| b.is_ascii_alphabetic())
        && number.len() == 7
        && number.bytes().all(|b| b.is_ascii_digit())
}

/// A DOI written plainly or as an address at doi.org, as lowercase `10.<registrant>/<suffix>`.
pub fn doi_from(input: &str) -> Option<String> {
    let input = input.trim();
    let doi = match path_at("doi.org", input) {
        Some(path) => path,
        None => strip_any_prefix(input, &["doi:", "info:doi/"]).to_owned(),
    };
    let doi = doi.strip_suffix('.').unwrap_or(&doi);
    let (registrant, suffix) = doi.strip_prefix("10.")?.split_once('/')?;
    (!registrant.is_empty() && !suffix.is_empty()).then(|| doi.to_ascii_lowercase())
}

/// An arXiv id written plainly or as an address at arxiv.org, without its version.
pub fn arxiv_id_from(input: &str) -> Option<String> {
    let input = input.trim();
    let id = match path_at("arxiv.org", input) {
        Some(path) => {
            // What kind of page it is stands before the id.
            let (_, id) = path.split_once('/')?;
            let id = id.split('#').next()?.trim_end_matches('/');
            id.strip_suffix(".pdf").unwrap_or(id).to_owned()
        }
        None => strip_any_prefix(input, &["arxiv:", "arxiv "]).to_owned(),
    };
    let id = strip_arxiv_decorations(&id);
    (is_new_style_arxiv(id) || is_old_style_arxiv(id)).then(|| id.to_ascii_lowercase())
}

/// The paper a DOI or an arXiv id stands for, written plainly or as an address. The DOI of an
/// arXiv paper counts as its arXiv id.
pub fn identifier_from(input: &str) -> Option<Identifier> {
    if let Some(id) = arxiv_id_from(input) {
        return Some(Identifier::ArxivId(id));
    }
    let doi = doi_from(input)?;
    Some(match doi.strip_prefix(ARXIV_DOI_PREFIX) {
        Some(id) => Identifier::ArxivId(id.to_owned()),
        None => Identifier::Doi(doi),
    })
}

/// An OpenAlex Work ID written plainly or as an address at openalex.org, as `W<digits>`.
pub fn work_id_from(input: &str) -> Option<String> {
    let input = input.trim();
    let path = path_at("openalex.org", input);
    let id = path.as_deref().unwrap_or(input).trim_end_matches('/');
    let digits = id.rsplit('/').next()?.strip_prefix(['W', 'w'])?;
    let is_number = !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit());
    is_number.then(|| format!("W{digits}"))
}

/// The first arXiv id printed in running text, as `arXiv:2401.01234` or `abs/2401.01234`.
pub fn find_arxiv_id(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    ["arxiv:", "abs/", "arxiv.", "arxiv "]
        .iter()
        .find_map(|marker| {
            lower
                .match_indices(marker)
                .find_map(|(at, _)| leading_arxiv_id(&lower[at + marker.len()..]))
        })
}

/// The arXiv id of a line that is the stamp arXiv puts on a paper, `arXiv:2401.01234v2 [cs.SE] 5 Jan 2024`.
pub(crate) fn printed_arxiv_id(line: &str) -> Option<String> {
    let mut words = line.trim().strip_prefix("arXiv:")?.split_whitespace();
    let (id, class) = (words.next()?, words.next()?);
    let is_stamp = strip_arxiv_decorations(id) != id && class.starts_with('[');
    is_stamp.then(|| arxiv_id_from(id)).flatten()
}

/// A line break may stand before the id or after its dot.
fn leading_arxiv_id(text: &str) -> Option<String> {
    let digits = |s: &str| {
        s.find(|c: char| !c.is_ascii_digit())
            .unwrap_or(s.len())
    };
    let text = text.trim_start();
    let (month, rest) = text.split_at(digits(text));
    let rest = rest.strip_prefix('.')?.trim_start();
    let id = format!("{month}.{}", &rest[..digits(rest)]);
    is_new_style_arxiv(&id).then_some(id)
}

/// The first DOI printed in running text.
pub fn find_doi(text: &str) -> Option<String> {
    let mut words = text.split_whitespace();
    while let Some(word) = words.next() {
        let Some(at) = word.find("10.") else {
            continue;
        };
        let mut candidate = word[at..].to_owned();
        // No DOI ends in these, so the line broke inside it.
        while candidate.ends_with(['/', '-']) {
            let Some(next) = words.next() else { break };
            candidate.push_str(next);
        }
        let candidate = candidate.trim_end_matches(['.', ',', ';', ')', ']', '}']);
        let is_registered = candidate
            .strip_prefix("10.")
            .and_then(|rest| rest.split(['.', '/']).next())
            .is_some_and(|registrant| {
                (4..=9).contains(&registrant.len())
                    && registrant.bytes().all(|b| b.is_ascii_digit())
            });
        if let (true, Some(doi)) = (is_registered, doi_from(candidate)) {
            return Some(doi);
        }
    }
    None
}
