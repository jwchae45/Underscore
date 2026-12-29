//! How AI apps on this machine start the MCP server.

use crate::error::{io_at, CoreError};
use crate::facade::Core;
use crate::papers::fs::atomic_write;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// What the server is called in the settings of an AI app.
const NAME: &str = "underscore";
const SERVERS: &str = "mcpServers";
const CONFIG: &str = "claude_desktop_config.json";
/// The settings as they were before this app changed them for the first time.
const CONFIG_BEFORE: &str = "claude_desktop_config.before-underscore.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ClaudeDesktop {
    /// It has never run on this machine.
    Missing,
    Unconnected,
    Connected,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AiApps {
    /// The program of the server, which an AI app starts itself.
    pub program: String,
    /// What most AI apps take in their settings.
    pub settings: String,
    pub claude_desktop: ClaudeDesktop,
}

pub struct Connections<'a> {
    core: &'a Core,
}

impl Core {
    pub fn ai_apps(&self) -> Connections<'_> {
        Connections { core: self }
    }
}

impl Connections<'_> {
    /// Fails when the server is not beside the app.
    pub fn state(&self) -> Result<AiApps, CoreError> {
        let program = self.program()?;
        let claude_desktop = match folder_of_claude() {
            None => ClaudeDesktop::Missing,
            Some(folder) => {
                let settings = read(&folder.join(CONFIG))?;
                let named = settings.get(SERVERS).and_then(|all| all.get(NAME));
                let command = named.and_then(|one| one.get("command")?.as_str());
                match command == Some(program.as_str()) {
                    true => ClaudeDesktop::Connected,
                    false => ClaudeDesktop::Unconnected,
                }
            }
        };
        let settings = json!({ SERVERS: { NAME: entry(&program) } });
        Ok(AiApps {
            settings: serde_json::to_string_pretty(&settings)?,
            program,
            claude_desktop,
        })
    }

    /// Writes the server into the settings of Claude Desktop, or takes it out. The other settings
    /// stay, and a copy from before the first change lies beside them. Claude Desktop reads them
    /// when it starts.
    pub fn connect_claude_desktop(&self, is_connected: bool) -> Result<(), CoreError> {
        let program = self.program()?;
        let folder = folder_of_claude()
            .ok_or_else(|| CoreError::InvalidInput("Claude Desktop is not here".to_owned()))?;
        let path = folder.join(CONFIG);
        let before = folder.join(CONFIG_BEFORE);
        let mut settings = read(&path)?;
        if path.is_file() && !before.exists() {
            std::fs::copy(&path, &before).map_err(|e| io_at(&before, e))?;
        }
        let servers = settings
            .entry(SERVERS)
            .or_insert_with(|| Value::Object(Map::new()));
        let servers = servers.as_object_mut().ok_or_else(|| unreadable(&path))?;
        match is_connected {
            true => servers.insert(NAME.to_owned(), entry(&program)),
            false => servers.remove(NAME),
        };
        atomic_write(&path, &serde_json::to_vec_pretty(&settings)?)
    }

    fn program(&self) -> Result<String, CoreError> {
        let name = format!("underscore-mcp{}", std::env::consts::EXE_SUFFIX);
        let beside = self.core.config().bundled_dir.as_ref();
        let program = beside.map(|folder| folder.join(&name));
        let program = program.filter(|program| program.is_file());
        let program = program
            .ok_or_else(|| CoreError::Unsupported(format!("{name} is not beside the app")))?;
        let program = program.to_string_lossy();
        // Other programs do not all take the long form of a path on Windows.
        Ok(program.strip_prefix(r"\\?\").unwrap_or(&program).to_owned())
    }
}

fn entry(program: &str) -> Value {
    json!({ "command": program, "args": [] })
}

fn folder_of_claude() -> Option<PathBuf> {
    let folder = dirs::config_dir()?.join("Claude");
    folder.is_dir().then_some(folder)
}

fn unreadable(path: &Path) -> CoreError {
    CoreError::InvalidInput(format!("{} cannot be read", path.display()))
}

/// Empty when there is no such file. Fails instead of losing what cannot be read.
fn read(path: &Path) -> Result<Map<String, Value>, CoreError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(io_at(path, e)),
    };
    match serde_json::from_slice(&bytes) {
        Ok(Value::Object(settings)) => Ok(settings),
        _ => Err(unreadable(path)),
    }
}
