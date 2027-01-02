//! Redirects are followed by hand so each hop is checked: http or https, no https-to-http
//! downgrade, a cap on hops, a bounded body.

use super::discovery::{to_programmatic_host, OaCandidate};
use crate::util::hex;
use reqwest::{redirect, Response, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::OnceLock;
use std::time::Duration;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
const MAX_REDIRECT_HOPS: usize = 5;
pub(crate) const MAX_BODY_BYTES: usize = 64 * 1024 * 1024;

fn http() -> Result<&'static reqwest::Client, String> {
    static CLIENT: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::Client::builder()
                .redirect(redirect::Policy::none())
                .connect_timeout(CONNECT_TIMEOUT)
                .timeout(REQUEST_TIMEOUT)
                .build()
                .map_err(describe)
        })
        .as_ref()
        .map_err(|e| format!("the fetch client could not be built: {e}"))
}

#[derive(Debug)]
pub struct DeliveredPdf {
    pub bytes: Vec<u8>,
    pub source: String,
    pub license: Option<String>,
    pub sha256: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FailureKind {
    Unreached,
    /// It answered with an error of HTTP.
    Status {
        status: u16,
    },
    /// It answered, but with something else, such as a web page.
    NotPdf,
    /// Only the reason tells it.
    Other,
}

/// Why an address gave nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    #[serde(flatten)]
    pub kind: FailureKind,
    pub host: String,
    pub reason: String,
}

impl Failure {
    fn new(kind: FailureKind, url: &Url, reason: String) -> Failure {
        Failure {
            kind,
            host: host_of(url).to_owned(),
            reason,
        }
    }
}

fn describe(error: reqwest::Error) -> String {
    error.without_url().to_string()
}

fn host_of(url: &Url) -> &str {
    url.host_str().unwrap_or_default()
}

/// Where a redirect leads.
fn next_address(url: &Url, response: &Response) -> Result<Url, String> {
    let host = host_of(url);
    let location = response
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| format!("{host} sent a redirect with no location header"))?;
    let next = url
        .join(location)
        .map_err(|_| format!("{host} sent a location header that does not resolve to a URL"))?;
    if !matches!(next.scheme(), "http" | "https") {
        return Err(format!(
            "{host} redirected to a URL scheme that is not http or https"
        ));
    }
    if url.scheme() == "https" && next.scheme() == "http" {
        return Err(format!("{host} redirected from https down to http"));
    }
    Ok(to_programmatic_host(next))
}

/// What an address answers with once its redirects are followed.
pub(crate) async fn get(address: &Url) -> Result<Response, Failure> {
    let mut visited = vec![address.clone()];
    loop {
        let url = &visited[visited.len() - 1];
        let host = host_of(url);
        let response = http()
            .map_err(|reason| Failure::new(FailureKind::Unreached, url, reason))?
            .get(url.clone())
            .send()
            .await
            .map_err(|e| {
                let reason = format!("request to {host} failed: {}", describe(e));
                Failure::new(FailureKind::Unreached, url, reason)
            })?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        if !status.is_redirection() {
            let status = status.as_u16();
            let reason = format!("{host} returned status {status}");
            return Err(Failure::new(FailureKind::Status { status }, url, reason));
        }
        let other = |reason| Failure::new(FailureKind::Other, url, reason);
        let next = next_address(url, &response).map_err(other)?;
        if visited.len() > MAX_REDIRECT_HOPS {
            let reason = format!("{host} redirected more than {MAX_REDIRECT_HOPS} times");
            return Err(other(reason));
        }
        if visited.contains(&next) {
            let reason = format!("{host} redirected back to a URL already visited");
            return Err(other(reason));
        }
        visited.push(next);
    }
}

/// The content type of an answer, when it is a web page.
pub(crate) fn page_type(response: &Response) -> Option<&str> {
    let content_type = response.headers().get("content-type")?.to_str().ok()?;
    let is_page = content_type
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("text/html");
    is_page.then_some(content_type)
}

pub(crate) async fn body_of(mut response: Response) -> Result<Vec<u8>, String> {
    let host = host_of(response.url()).to_owned();
    let mut bytes: Vec<u8> = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| format!("reading from {host} failed: {}", describe(e)))?
    {
        if bytes.len() + chunk.len() > MAX_BODY_BYTES {
            return Err(format!("{host} sent more than {MAX_BODY_BYTES} bytes"));
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

/// The PDF at an address, and the host that sent it.
async fn get_pdf(address: &Url) -> Result<(Vec<u8>, String), Failure> {
    let response = get(address).await?;
    let from = response.url().clone();
    let host = host_of(&from).to_owned();
    if let Some(content_type) = page_type(&response) {
        let reason = format!("{host} answered with {content_type}, which is not a PDF");
        return Err(Failure::new(FailureKind::NotPdf, &from, reason));
    }
    let bytes = body_of(response)
        .await
        .map_err(|reason| Failure::new(FailureKind::Other, &from, reason))?;
    if !bytes.starts_with(b"%PDF") {
        let reason = format!("{host} answered with bytes that are not a PDF");
        return Err(Failure::new(FailureKind::NotPdf, &from, reason));
    }
    Ok((bytes, host))
}

/// The PDF from the first location that delivers one, or why the last one did not.
pub async fn fetch(candidates: &[OaCandidate]) -> Result<DeliveredPdf, Option<Failure>> {
    let mut failure = None;
    for candidate in candidates {
        match get_pdf(&candidate.url).await {
            Ok((bytes, source)) => {
                return Ok(DeliveredPdf {
                    sha256: hex(&Sha256::digest(&bytes)),
                    bytes,
                    source,
                    license: candidate.license.clone(),
                });
            }
            Err(why) => failure = Some(why),
        }
    }
    Err(failure)
}
