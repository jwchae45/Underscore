//! The calls of the Notion API that keeping papers there needs.

use super::Field;
use crate::error::CoreError;
use crate::secret::Secret;
use reqwest::{Method, RequestBuilder, StatusCode};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::sync::Mutex;
use tokio::time::Instant;

const BASE_URL: &str = "https://api.notion.com";
const VERSION: &str = "2026-12-01";
/// All plans but the dearest allow 180 requests a minute.
const BETWEEN_REQUESTS: Duration = Duration::from_millis(340);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// A part of a file has to go up a slow line within it.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
const MAX_ATTEMPTS: u32 = 5;
const PATIENCE: Duration = Duration::from_secs(2);
/// A larger file goes in parts, of which each but the last has 5 to 20 MiB.
const LARGEST_WHOLE: usize = 20 * 1024 * 1024;
const PART: usize = 10 * 1024 * 1024;
/// What a workspace takes that does not say it: the limit of the free ones.
const LIMIT_OF_FREE: u64 = 5 * 1024 * 1024;

static LAST_REQUEST: Mutex<Option<Instant>> = Mutex::const_new(None);

pub(super) struct Account {
    pub workspace_id: String,
    pub workspace: String,
    /// The most bytes of one file.
    pub limit: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NotionPage {
    pub id: String,
    pub title: String,
}

pub(super) struct MadeDatabase {
    pub data_source_id: String,
    pub url: String,
}

pub(super) struct Api {
    http: reqwest::Client,
    base: String,
    token: Secret<String>,
}

fn unreachable(e: reqwest::Error) -> CoreError {
    CoreError::Network(format!("the request to Notion failed: {}", e.without_url()))
}

fn unexpected(what: &str) -> CoreError {
    CoreError::Notion(format!("the answer of Notion has no {what}"))
}

fn text<'a>(value: &'a Value, path: &str) -> Result<&'a str, CoreError> {
    let found = value.pointer(path).and_then(Value::as_str);
    found.ok_or_else(|| unexpected(path))
}

impl Api {
    pub fn new(token: Secret<String>) -> Result<Api, CoreError> {
        let http = reqwest::Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(unreachable)?;
        // A development seam: a stand-in for Notion. Release builds ignore it.
        let stand_in = std::env::var("UNDERSCORE_NOTION_URL").ok();
        let base = stand_in.filter(|_| cfg!(debug_assertions));
        Ok(Api {
            http,
            base: base.unwrap_or_else(|| BASE_URL.to_owned()),
            token,
        })
    }

    /// Sends what `build` makes, again when Notion asks to wait.
    async fn send(
        &self,
        method: Method,
        path: &str,
        build: impl Fn(RequestBuilder) -> Result<RequestBuilder, CoreError>,
    ) -> Result<Value, CoreError> {
        let mut attempt = 1;
        loop {
            {
                let mut last = LAST_REQUEST.lock().await;
                if let Some(last) = *last {
                    tokio::time::sleep_until(last + BETWEEN_REQUESTS).await;
                }
                *last = Some(Instant::now());
            }
            let request = self
                .http
                .request(method.clone(), format!("{}/v1/{path}", self.base))
                .bearer_auth(self.token.expose())
                .header("Notion-Version", VERSION);
            let answer = build(request)?.send().await.map_err(unreachable)?;
            let status = answer.status();
            let wait = answer.headers().get("retry-after");
            let wait = wait.and_then(|v| v.to_str().ok()?.parse().ok());
            let body = answer.text().await.map_err(unreachable)?;
            let busy = status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error();
            if busy && attempt < MAX_ATTEMPTS {
                let wait = wait.map_or(PATIENCE * attempt, Duration::from_secs);
                tokio::time::sleep(wait).await;
                attempt += 1;
                continue;
            }
            let told: Value = serde_json::from_str(&body).unwrap_or_default();
            if status.is_success() {
                return Ok(told);
            }
            let reason = told["message"].as_str().unwrap_or("no reason given");
            return Err(match status {
                StatusCode::UNAUTHORIZED => CoreError::KeyRejected("Notion"),
                _ => CoreError::Notion(format!("Notion answered {}: {reason}", status.as_u16())),
            });
        }
    }

    async fn get(&self, path: &str) -> Result<Value, CoreError> {
        self.send(Method::GET, path, Ok).await
    }

    async fn post(&self, path: &str, body: Value) -> Result<Value, CoreError> {
        self.send(Method::POST, path, |request| Ok(request.json(&body)))
            .await
    }

    pub async fn account(&self) -> Result<Account, CoreError> {
        let me = self.get("users/me").await?;
        let bot = &me["bot"];
        let name = bot["workspace_name"].as_str().unwrap_or("Notion");
        // Without the id of the workspace that of the user tells two tokens apart.
        let id = bot["workspace_id"]
            .as_str()
            .map_or_else(|| text(&me, "/id"), Ok)?;
        let limit = &bot["workspace_limits"]["max_file_upload_size_in_bytes"];
        Ok(Account {
            workspace_id: id.to_owned(),
            workspace: name.to_owned(),
            limit: limit.as_u64().unwrap_or(LIMIT_OF_FREE),
        })
    }

    /// Pages that are not rows of a database, those changed last first.
    pub async fn pages(&self, title: &str) -> Result<Vec<NotionPage>, CoreError> {
        let found = self
            .post(
                "search",
                json!({
                    "query": title,
                    "filter": { "property": "object", "value": "page" },
                    "sort": { "timestamp": "last_edited_time", "direction": "descending" },
                    "page_size": 100,
                }),
            )
            .await?;
        let pages = found["results"]
            .as_array()
            .ok_or_else(|| unexpected("results"))?;
        let own = pages.iter().filter(|page| {
            let parent = page["parent"]["type"].as_str().unwrap_or_default();
            !matches!(parent, "data_source_id" | "database_id")
        });
        Ok(own
            .filter_map(|page| {
                let properties = page["properties"].as_object()?;
                let title = properties.values().find_map(|p| p["title"].as_array())?;
                let title: String = title
                    .iter()
                    .filter_map(|part| part["plain_text"].as_str())
                    .collect();
                let id = page["id"].as_str()?.to_owned();
                Some(NotionPage { id, title })
            })
            .collect())
    }

    pub async fn is_empty(&self, page_id: &str) -> Result<bool, CoreError> {
        let path = format!("blocks/{page_id}/children?page_size=1");
        let children = self.get(&path).await?;
        let children = children["results"].as_array();
        Ok(children.ok_or_else(|| unexpected("results"))?.is_empty())
    }

    pub async fn create_database(
        &self,
        page_id: &str,
        title: &str,
        columns: &BTreeMap<Field, String>,
    ) -> Result<MadeDatabase, CoreError> {
        let properties: serde_json::Map<String, Value> = columns
            .iter()
            .map(|(field, name)| (name.clone(), field.schema()))
            .collect();
        let made = self
            .post(
                "databases",
                json!({
                    "parent": { "type": "page_id", "page_id": page_id },
                    "title": [{ "type": "text", "text": { "content": title } }],
                    "initial_data_source": { "properties": properties },
                }),
            )
            .await?;
        Ok(MadeDatabase {
            data_source_id: text(&made, "/data_sources/0/id")?.to_owned(),
            url: text(&made, "/url")?.to_owned(),
        })
    }

    /// Tells the bytes that have arrived after each part. Gives the id to put into a page, which
    /// has to be done within the hour.
    pub async fn upload(
        &self,
        name: &str,
        bytes: &[u8],
        tell: impl Fn(u64),
    ) -> Result<String, CoreError> {
        let is_whole = bytes.len() <= LARGEST_WHOLE;
        let parts: Vec<&[u8]> = match is_whole {
            true => vec![bytes],
            false => bytes.chunks(PART).collect(),
        };
        let mut about = json!({ "filename": name, "content_type": "application/pdf" });
        if !is_whole {
            about["mode"] = json!("multi_part");
            about["number_of_parts"] = json!(parts.len());
        }
        let upload = self.post("file_uploads", about).await?;
        let id = text(&upload, "/id")?.to_owned();
        let mut sent = 0;
        for (at, part) in parts.iter().enumerate() {
            let path = format!("file_uploads/{id}/send");
            self.send(Method::POST, &path, |request| {
                let file = reqwest::multipart::Part::bytes(part.to_vec())
                    .file_name(name.to_owned())
                    .mime_str("application/pdf")
                    .map_err(unreachable)?;
                let mut form = reqwest::multipart::Form::new().part("file", file);
                if !is_whole {
                    form = form.text("part_number", (at + 1).to_string());
                }
                Ok(request.multipart(form))
            })
            .await?;
            sent += part.len() as u64;
            tell(sent);
        }
        if !is_whole {
            self.post(&format!("file_uploads/{id}/complete"), json!({}))
                .await?;
        }
        Ok(id)
    }

    /// Gives the id of the page.
    pub async fn create_page(
        &self,
        data_source_id: &str,
        properties: Value,
    ) -> Result<String, CoreError> {
        let parent = json!({ "type": "data_source_id", "data_source_id": data_source_id });
        let page = json!({ "parent": parent, "properties": properties });
        Ok(text(&self.post("pages", page).await?, "/id")?.to_owned())
    }

    /// `false` when the page is gone or in the trash.
    pub async fn update_page(&self, id: &str, properties: Value) -> Result<bool, CoreError> {
        if !self.has_page(id).await? {
            return Ok(false);
        }
        let body = json!({ "properties": properties });
        self.send(Method::PATCH, &format!("pages/{id}"), |request| {
            Ok(request.json(&body))
        })
        .await?;
        Ok(true)
    }

    pub async fn has_page(&self, id: &str) -> Result<bool, CoreError> {
        match self.get(&format!("pages/{id}")).await {
            Ok(page) => Ok(page["in_trash"] != json!(true)),
            Err(CoreError::Notion(reason)) if reason.starts_with("Notion answered 404") => {
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    /// The first file in a column of a page.
    pub async fn file_of(&self, page_id: &str, column: &str) -> Result<Vec<u8>, CoreError> {
        let page = self.get(&format!("pages/{page_id}")).await?;
        let file = &page["properties"][column]["files"][0];
        let url = file["file"]["url"].as_str().ok_or_else(|| {
            CoreError::Notion(format!("the page has no file in the column {column:?}"))
        })?;
        // The address is signed and takes no token.
        let answer = self.http.get(url).send().await.map_err(unreachable)?;
        let answer = answer.error_for_status().map_err(unreachable)?;
        Ok(answer.bytes().await.map_err(unreachable)?.to_vec())
    }
}
