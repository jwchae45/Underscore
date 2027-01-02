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
    /// The token is that of an internal connection, which sees only the pages that were shared with it.
    pub is_internal: bool,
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

/// Notion tells names apart without regard to case.
fn is_named_alike(a: &Value, b: &Value) -> bool {
    let name = |option: &Value| option["name"].as_str().unwrap_or_default().to_lowercase();
    name(a) == name(b)
}

/// An option that is named by its id stays as it is.
fn kept(option: &Value) -> Value {
    json!({ "id": option["id"] })
}

/// As many as one answer can have.
const ENOUGH_PAGES: usize = 100;

fn title_of(page: &Value) -> Option<String> {
    let properties = page["properties"].as_object()?;
    let title = properties.values().find_map(|p| p["title"].as_array())?;
    let parts = title.iter().filter_map(|part| part["plain_text"].as_str());
    Some(parts.collect())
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

    async fn patch(&self, path: &str, body: Value) -> Result<Value, CoreError> {
        self.send(Method::PATCH, path, |request| Ok(request.json(&body)))
            .await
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
            is_internal: bot["owner"]["type"] == "workspace",
        })
    }

    /// Pages that are not rows of a database, those changed last first.
    pub async fn pages(&self, title: &str) -> Result<Vec<NotionPage>, CoreError> {
        let mut body = json!({
            "query": title,
            "filter": { "property": "object", "value": "page" },
            "sort": { "timestamp": "last_edited_time", "direction": "descending" },
            "page_size": 100,
        });
        let mut own = Vec::new();
        // The rows of databases cannot be left out of the search, and a hundred of them can come first.
        loop {
            let found = self.post("search", body.clone()).await?;
            let pages = found["results"]
                .as_array()
                .ok_or_else(|| unexpected("results"))?;
            own.extend(pages.iter().filter_map(|page| {
                let parent = page["parent"]["type"].as_str().unwrap_or_default();
                let is_row = matches!(parent, "data_source_id" | "database_id");
                if is_row || page["in_trash"] == json!(true) {
                    return None;
                }
                let id = page["id"].as_str()?.to_owned();
                let title = title_of(page)?;
                Some(NotionPage { id, title })
            }));
            match &found["next_cursor"] {
                Value::String(next) if own.len() < ENOUGH_PAGES => body["start_cursor"] = json!(next),
                _ => return Ok(own),
            }
        }
    }

    /// A page of the user's own, outside of all others. Gives its id. Notion refuses it to the token
    /// of an internal connection, which is for pages that were shared with it.
    pub async fn create_private_page(&self, title: &str) -> Result<String, CoreError> {
        let page = json!({
            "parent": { "type": "workspace", "workspace": true },
            "properties": { "title": { "title": [{ "text": { "content": title } }] } },
        });
        Ok(text(&self.post("pages", page).await?, "/id")?.to_owned())
    }

    pub async fn page_title(&self, page_id: &str) -> Result<String, CoreError> {
        let page = self.get(&format!("pages/{page_id}")).await?;
        title_of(&page).ok_or_else(|| unexpected("title"))
    }

    async fn database_of(&self, data_source_id: &str) -> Result<(String, Value), CoreError> {
        let source = self.get(&format!("data_sources/{data_source_id}")).await?;
        Ok((text(&source, "/parent/database_id")?.to_owned(), source))
    }

    /// Of the page that the database is on.
    pub async fn title_above(&self, data_source_id: &str) -> Result<String, CoreError> {
        let (database, _) = self.database_of(data_source_id).await?;
        let database = self.get(&format!("databases/{database}")).await?;
        self.page_title(text(&database, "/parent/page_id")?).await
    }

    /// Adds the options that a status column lacks. Does nothing when there is no such column.
    pub async fn add_options(
        &self,
        data_source_id: &str,
        column: &str,
        options: &[Value],
    ) -> Result<(), CoreError> {
        self.set_options(data_source_id, column, |known| {
            let lacks = |option: &&Value| known.iter().all(|one| !is_named_alike(one, option));
            let new: Vec<Value> = options.iter().filter(lacks).cloned().collect();
            (!new.is_empty()).then(|| known.iter().map(kept).chain(new).collect())
        })
        .await
    }

    /// Takes options out of a status column that no page has.
    pub async fn remove_unused(
        &self,
        data_source_id: &str,
        column: &str,
        names: &[&str],
    ) -> Result<(), CoreError> {
        let path = format!("data_sources/{data_source_id}");
        let source = self.get(&path).await?;
        let known = source["properties"][column]["status"]["options"].as_array();
        let is_meant = |one: &&Value| {
            let mut names = names.iter();
            names.any(|name| is_named_alike(one, &json!({ "name": name })))
        };
        let mut unused = Vec::new();
        // Notion refuses to look for an option that the column does not have.
        for option in known.into_iter().flatten().filter(is_meant) {
            let having = json!({
                "filter": { "property": column, "status": { "equals": option["name"] } },
                "page_size": 1,
            });
            let having = self.post(&format!("{path}/query"), having).await?;
            if having["results"].as_array().is_some_and(Vec::is_empty) {
                unused.push(option);
            }
        }
        self.set_options(data_source_id, column, |known| {
            let is_unused = |one: &&Value| unused.iter().any(|name| is_named_alike(one, name));
            let stays: Vec<Value> = known.iter().filter(|o| !is_unused(o)).map(kept).collect();
            (stays.len() < known.len()).then_some(stays)
        })
        .await
    }

    async fn set_options(
        &self,
        data_source_id: &str,
        column: &str,
        change: impl FnOnce(&[Value]) -> Option<Vec<Value>>,
    ) -> Result<(), CoreError> {
        let path = format!("data_sources/{data_source_id}");
        let source = self.get(&path).await?;
        // The user may have changed the column since.
        let Some(known) = source["properties"][column]["status"]["options"].as_array() else {
            return Ok(());
        };
        let Some(options) = change(known) else {
            return Ok(());
        };
        let properties = json!({ column: { "status": { "options": options } } });
        self.patch(&path, json!({ "properties": properties }))
            .await?;
        Ok(())
    }

    /// Puts these columns first in each table of a database. Notion lists new ones by their names.
    pub async fn order_columns(
        &self,
        data_source_id: &str,
        columns: &[&String],
    ) -> Result<(), CoreError> {
        let (database, source) = self.database_of(data_source_id).await?;
        let first = columns
            .iter()
            .filter_map(|name| source["properties"][name.as_str()]["id"].as_str());
        let first: Vec<&str> = first.collect();
        let views = self.get(&format!("views?database_id={database}")).await?;
        for view in views["results"].as_array().into_iter().flatten() {
            let path = format!("views/{}", text(view, "/id")?);
            let view = self.get(&path).await?;
            if view["type"] != "table" {
                continue;
            }
            let shown = view["configuration"]["properties"].as_array();
            let shown = shown.cloned().unwrap_or_default();
            let of = |id: &str| shown.iter().find(|one| one["property_id"] == id).cloned();
            let ordered = first.iter().map(|id| {
                of(id).unwrap_or_else(|| json!({ "property_id": id, "visible": true }))
            });
            let is_other = |one: &&Value| !first.iter().any(|id| one["property_id"] == *id);
            // One that is not listed is hidden.
            let others = shown.iter().filter(is_other).cloned();
            let properties: Vec<Value> = ordered.chain(others).collect();
            let configuration = json!({ "type": "table", "properties": properties });
            self.patch(&path, json!({ "configuration": configuration }))
                .await?;
        }
        Ok(())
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
        self.patch(&format!("pages/{id}"), body).await?;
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
