//! Which paper an address given by the user stands for.

use crate::error::CoreError;
use crate::identifiers::{
    arxiv_id_from, doi_from, find_doi, identifier_from, work_id_from, Identifier,
};
use crate::oa::fetcher::{self, FailureKind};
use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer};
use percent_encoding::percent_decode_str;
use std::cell::{Cell, RefCell};
use url::Url;

pub(crate) enum Named {
    Work(String),
    Paper(Identifier),
}

/// Whether a text is an address or an identifier and not words of a title.
pub fn is_address(text: &str) -> bool {
    let text = text.trim();
    let is_web = |url: Url| matches!(url.scheme(), "http" | "https");
    work_id_from(text).is_some()
        || identifier_from(text).is_some()
        || Url::parse(text).is_ok_and(is_web)
}

/// Reads the page at the address when the address itself does not say.
pub(crate) async fn identify(address: &str) -> Result<Named, CoreError> {
    let address = address.trim();
    if let Some(work_id) = work_id_from(address) {
        return Ok(Named::Work(work_id));
    }
    if let Some(identifier) = identifier_from(address) {
        return Ok(Named::Paper(identifier));
    }
    let unidentified = || CoreError::UnidentifiedAddress(address.to_owned());
    let url = Url::parse(address)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .ok_or_else(unidentified)?;
    let on_page = identifier_on_page(&url).await;
    if let Ok(Some(identifier)) = on_page {
        return Ok(Named::Paper(identifier));
    }
    // Several publishers refuse programs but have the DOI in their addresses.
    if let Some(identifier) = identifier_in(&url) {
        return Ok(Named::Paper(identifier));
    }
    Err(on_page.map_or_else(CoreError::Network, |_| unidentified()))
}

fn identifier_in(url: &Url) -> Option<Identifier> {
    let path = percent_decode_str(url.path()).decode_utf8_lossy();
    let doi = find_doi(path.trim_end_matches(".pdf"))
        .or_else(|| url.query_pairs().find_map(|(_, value)| find_doi(&value)))?;
    identifier_from(&doi)
}

async fn identifier_on_page(url: &Url) -> Result<Option<Identifier>, String> {
    let response = match fetcher::get(url).await {
        Ok(response) => response,
        Err(why) if why.kind == FailureKind::Unreached => return Err(why.reason),
        Err(_) => return Ok(None),
    };
    if fetcher::page_type(&response).is_none() {
        return Ok(None);
    }
    let page = fetcher::body_of(response).await?;
    Ok(identifier_in_head(&String::from_utf8_lossy(&page)))
}

/// The names and contents of the `<meta>` tags before a page's body.
#[derive(Default)]
struct MetaTags {
    found: RefCell<Vec<(StrTendril, StrTendril)>>,
    has_body_begun: Cell<bool>,
}

impl TokenSink for MetaTags {
    type Handle = ();

    fn process_token(&self, token: Token, _line_number: u64) -> TokenSinkResult<()> {
        let Token::TagToken(tag) = token else {
            return TokenSinkResult::Continue;
        };
        if tag.kind == TagKind::EndTag || self.has_body_begun.get() {
            return TokenSinkResult::Continue;
        }
        match &*tag.name {
            "body" => self.has_body_begun.set(true),
            "meta" => {
                let attribute = |name: &str| {
                    let mut attributes = tag.attrs.iter();
                    let own = attributes.find(|attribute| &*attribute.name.local == name);
                    own.map(|attribute| attribute.value.clone())
                };
                if let (Some(name), Some(content)) = (attribute("name"), attribute("content")) {
                    self.found.borrow_mut().push((name, content));
                }
            }
            "title" => return TokenSinkResult::RawData(RawKind::Rcdata),
            "script" => return TokenSinkResult::RawData(RawKind::ScriptData),
            "style" => return TokenSinkResult::RawData(RawKind::Rawtext),
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

fn identifier_in_head(page: &str) -> Option<Identifier> {
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(page));
    let tokenizer = Tokenizer::new(MetaTags::default(), Default::default());
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    let tags = tokenizer.sink.found.take();
    let contents = |wanted: &'static str| {
        let named = tags
            .iter()
            .filter(move |(name, _)| name.trim().eq_ignore_ascii_case(wanted));
        named.map(|(_, content)| &**content)
    };
    let by_doi = |content: &str| identifier_from(&doi_from(content)?);
    contents("citation_doi")
        .find_map(by_doi)
        .or_else(|| {
            contents("citation_arxiv_id")
                .find_map(arxiv_id_from)
                .map(Identifier::ArxivId)
        })
        .or_else(|| contents("dc.identifier").find_map(by_doi))
}
