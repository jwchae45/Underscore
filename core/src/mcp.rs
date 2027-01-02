//! Whether AI apps may use the library on this machine, and what they did with it.

use crate::error::{io_at, CoreError};
use crate::facade::Core;
use crate::papers::fs::atomic_write;
use crate::turn::Turn;
use crate::undo::RowChange;
use crate::util::now;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime};

/// What they take away the user cannot bring back in the app.
const DENIED_AT_FIRST: [&str; 4] = [
    "delete_mark",
    "delete_project",
    "delete_reference",
    "delete_tag",
];
const CHOICE_FILE: &str = "mcp.json";
const LOG_DIR: &str = "mcp-log";
/// Beside the days of the log.
const UNDONE_FILE: &str = "undone.json";

/// It is not kept in the library, which another machine may use too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpChoice {
    pub is_on: bool,
    /// For how many days calls are kept, 0 for none and `None` for ever.
    pub log_days: Option<u16>,
    /// The names of the tools that no AI app may call.
    pub denied: BTreeSet<String>,
}

impl McpChoice {
    pub fn allows(&self, tool: &str) -> bool {
        !self.denied.contains(tool)
    }
}

impl Default for McpChoice {
    fn default() -> Self {
        McpChoice {
            is_on: true,
            log_days: Some(7),
            denied: DENIED_AT_FIRST.map(str::to_owned).into(),
        }
    }
}

/// A tool that an AI app called.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpCall {
    /// When it ended, in UTC.
    pub at: String,
    /// The name the AI app gives itself.
    pub app: Option<String>,
    pub tool: String,
    pub arguments: Value,
    pub error: Option<String>,
    pub milliseconds: u64,
    /// What it did to the library. Left out of what [`Mcp::calls`] gives, which only says whether
    /// it can be undone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<RowChange>,
    /// The papers folder that it changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library: Option<PathBuf>,
    #[serde(default)]
    pub undo: Undo,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Undo {
    /// It changed nothing that can be brought back.
    #[default]
    Impossible,
    Possible,
    Done,
}

/// A call whose changes the user has taken back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Undone {
    /// Of the call, which it is known by.
    pub at: String,
    pub app: Option<String>,
    pub tool: String,
    /// The AI app has been told.
    is_told: bool,
}

pub struct Mcp {
    app_config_dir: PathBuf,
    choice_file: PathBuf,
    log_dir: PathBuf,
}

impl Core {
    pub fn mcp(&self) -> Mcp {
        Mcp::new(&self.config().app_config_dir)
    }

    /// Takes back what one call did, and nothing that came after it. Fails with `ChangedSince` when
    /// that was changed again, and with `InvalidInput` when the call is not in the log any more, was
    /// undone already or changed another library.
    pub async fn undo_mcp_call(&self, at: &str) -> Result<(), CoreError> {
        let mcp = self.mcp();
        let _alone = mcp.alone().await?;
        let call = mcp.call(at)?.filter(|call| !call.changes.is_empty());
        let here = self.papers_dir()?;
        let call = call
            .filter(|call| call.library.as_ref() == Some(&here))
            .ok_or_else(|| CoreError::InvalidInput("this call cannot be undone".to_owned()))?;
        if mcp.undone()?.iter().any(|one| one.at == at) {
            return Err(CoreError::InvalidInput("it is undone already".to_owned()));
        }
        self.take_back(&call.changes).await?;
        mcp.change_undone(|undone| {
            undone.push(Undone {
                at: call.at,
                app: call.app,
                tool: call.tool,
                is_told: false,
            });
        })
    }
}

impl Mcp {
    /// Needs no library, as an AI app may ask before there is one.
    pub fn new(app_config_dir: &Path) -> Mcp {
        Mcp {
            app_config_dir: app_config_dir.to_owned(),
            choice_file: app_config_dir.join(CHOICE_FILE),
            log_dir: app_config_dir.join(LOG_DIR),
        }
    }

    /// Waits until no AI app changes the library and nothing is taken back. Lasts until what it
    /// gives is dropped. Every AI app has a server of its own, so this holds between programs.
    pub async fn alone(&self) -> Result<Turn, CoreError> {
        Turn::of_change(&self.app_config_dir).await
    }

    pub fn choice(&self) -> Result<McpChoice, CoreError> {
        match std::fs::read(&self.choice_file) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(McpChoice::default()),
            Err(e) => Err(io_at(&self.choice_file, e)),
        }
    }

    /// Counts from the next call on. Calls that are too old by it are deleted at once.
    pub fn choose(&self, choice: &McpChoice) -> Result<(), CoreError> {
        atomic_write(&self.choice_file, &serde_json::to_vec_pretty(choice)?)?;
        self.forget(choice.log_days)
    }

    /// `at` is set here.
    pub fn keep(&self, call: McpCall) -> Result<(), CoreError> {
        let days = self.choice()?.log_days;
        self.forget(days)?;
        if days == Some(0) {
            return Ok(());
        }
        let mut line = serde_json::to_vec(&McpCall { at: now(), ..call })?;
        line.push(b'\n');
        std::fs::create_dir_all(&self.log_dir).map_err(|e| io_at(&self.log_dir, e))?;
        let path = self.file_of(today());
        let file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(&path);
        // In one piece, as every AI app has a server of its own.
        let written = file.and_then(|mut file| file.write_all(&line));
        written.map_err(|e| io_at(&path, e))
    }

    /// The calls that are kept, the newest first: at most so many, and only those before a time.
    pub fn calls(&self, before: Option<&str>, most: usize) -> Result<Vec<McpCall>, CoreError> {
        let mut days = self.days()?;
        days.sort_by(|a, b| b.cmp(a));
        let mut calls = Vec::new();
        for day in days {
            let path = self.file_of(day);
            let text = std::fs::read_to_string(&path).map_err(|e| io_at(&path, e))?;
            // A line is broken when the machine went off while it was written.
            let kept = text.lines().rev().map(serde_json::from_str::<McpCall>);
            let kept = kept.flatten();
            calls.extend(kept.filter(|call| before.is_none_or(|before| call.at.as_str() < before)));
            if calls.len() >= most {
                break;
            }
        }
        calls.truncate(most);
        let undone = self.undone()?;
        for call in &mut calls {
            let is_undone = undone.iter().any(|one| one.at == call.at);
            call.undo = match (std::mem::take(&mut call.changes).is_empty(), is_undone) {
                (true, _) => Undo::Impossible,
                (_, true) => Undo::Done,
                _ => Undo::Possible,
            };
        }
        Ok(calls)
    }

    fn call(&self, at: &str) -> Result<Option<McpCall>, CoreError> {
        let Some(day) = at.get(..10).and_then(day_of) else {
            return Ok(None);
        };
        let path = self.file_of(day);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io_at(&path, e)),
        };
        let kept = text.lines().map(serde_json::from_str::<McpCall>);
        Ok(kept.flatten().find(|call| call.at == at))
    }

    fn undone(&self) -> Result<Vec<Undone>, CoreError> {
        let path = self.log_dir.join(UNDONE_FILE);
        match std::fs::read(&path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(io_at(&path, e)),
        }
    }

    fn change_undone(&self, change: impl FnOnce(&mut Vec<Undone>)) -> Result<(), CoreError> {
        let _alone = Turn::of_undone(&self.app_config_dir)?;
        let mut undone = self.undone()?;
        change(&mut undone);
        let path = self.log_dir.join(UNDONE_FILE);
        atomic_write(&path, &serde_json::to_vec_pretty(&undone)?)
    }

    /// The calls of an AI app that the user has taken back since it was told last.
    pub fn news_for(&self, app: Option<&str>) -> Result<Vec<Undone>, CoreError> {
        let is_new = |one: &Undone| !one.is_told && one.app.as_deref() == app;
        let mut news = Vec::new();
        if self.undone()?.iter().any(is_new) {
            self.change_undone(|undone| {
                for one in undone.iter_mut().filter(|one| is_new(one)) {
                    one.is_told = true;
                    news.push(one.clone());
                }
            })?;
        }
        Ok(news)
    }

    pub fn clear(&self) -> Result<(), CoreError> {
        self.forget(Some(0))
    }

    fn file_of(&self, day: Date) -> PathBuf {
        self.log_dir.join(format!("{day}.jsonl"))
    }

    fn days(&self) -> Result<Vec<Date>, CoreError> {
        let files = match std::fs::read_dir(&self.log_dir) {
            Ok(files) => files,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(io_at(&self.log_dir, e)),
        };
        let day = |file: std::fs::DirEntry| {
            let name = file.file_name().into_string().ok()?;
            day_of(name.strip_suffix(".jsonl")?)
        };
        Ok(files.flatten().filter_map(day).collect())
    }

    /// Deletes the days before the last ones.
    fn forget(&self, days: Option<u16>) -> Result<(), CoreError> {
        let Some(days) = days else {
            return Ok(());
        };
        let first = today() - Duration::days(i64::from(days) - 1);
        for day in self.days()?.into_iter().filter(|day| *day < first) {
            let path = self.file_of(day);
            match std::fs::remove_file(&path) {
                // Another server was faster.
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(io_at(&path, e)),
                _ => {}
            }
        }
        let is_kept = |one: &Undone| {
            let day = one.at.get(..10).and_then(day_of);
            day.is_some_and(|day| day >= first)
        };
        match self.undone()?.iter().all(is_kept) {
            true => Ok(()),
            false => self.change_undone(|undone| undone.retain(is_kept)),
        }
    }
}

fn day_of(day: &str) -> Option<Date> {
    Date::parse(day, format_description!("[year]-[month]-[day]")).ok()
}

fn today() -> Date {
    OffsetDateTime::now_utc().date()
}
