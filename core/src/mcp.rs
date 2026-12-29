//! Whether AI apps may use the library on this machine, and what they did with it.

use crate::error::{io_at, CoreError};
use crate::facade::Core;
use crate::papers::fs::atomic_write;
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

/// It is not kept in the library, which another machine may use too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpChoice {
    pub is_on: bool,
    /// For how many days calls are kept, 0 for none.
    pub log_days: u16,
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
            log_days: 7,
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
}

pub struct Mcp {
    choice_file: PathBuf,
    log_dir: PathBuf,
}

impl Core {
    pub fn mcp(&self) -> Mcp {
        Mcp::new(&self.config().app_config_dir)
    }
}

impl Mcp {
    /// Needs no library, as an AI app may ask before there is one.
    pub fn new(app_config_dir: &Path) -> Mcp {
        Mcp {
            choice_file: app_config_dir.join(CHOICE_FILE),
            log_dir: app_config_dir.join(LOG_DIR),
        }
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

    pub fn keep(
        &self,
        app: Option<String>,
        tool: String,
        arguments: Value,
        error: Option<String>,
        took: std::time::Duration,
    ) -> Result<(), CoreError> {
        let days = self.choice()?.log_days;
        self.forget(days)?;
        if days == 0 {
            return Ok(());
        }
        let mut line = serde_json::to_vec(&McpCall {
            at: now(),
            app,
            tool,
            arguments,
            error,
            milliseconds: took.as_millis() as u64,
        })?;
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
        Ok(calls)
    }

    pub fn clear(&self) -> Result<(), CoreError> {
        self.forget(0)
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
            let day = name.strip_suffix(".jsonl")?;
            Date::parse(day, format_description!("[year]-[month]-[day]")).ok()
        };
        Ok(files.flatten().filter_map(day).collect())
    }

    /// Deletes the days before the last ones.
    fn forget(&self, days: u16) -> Result<(), CoreError> {
        let first = today() - Duration::days(i64::from(days) - 1);
        for day in self.days()?.into_iter().filter(|day| *day < first) {
            let path = self.file_of(day);
            match std::fs::remove_file(&path) {
                // Another server was faster.
                Err(e) if e.kind() != ErrorKind::NotFound => return Err(io_at(&path, e)),
                _ => {}
            }
        }
        Ok(())
    }
}

fn today() -> Date {
    OffsetDateTime::now_utc().date()
}
