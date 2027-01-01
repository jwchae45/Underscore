//! How AI apps on this machine start the MCP server.

use crate::error::{io_at, CoreError};
use crate::facade::Core;
use crate::papers::fs::atomic_write;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use toml_edit::{value, Array, DocumentMut, Item, Table};

/// What the server is called in the settings of an AI app.
const NAME: &str = "underscore";
const SERVERS: &str = "mcpServers";

/// Those whose settings are documented, which this app can write itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiApp {
    ClaudeDesktop,
    Codex,
    Copilot,
    Cursor,
    GeminiCli,
    Windsurf,
}

impl AiApp {
    const ALL: [AiApp; 6] = [
        AiApp::ClaudeDesktop,
        AiApp::Codex,
        AiApp::Copilot,
        AiApp::Cursor,
        AiApp::GeminiCli,
        AiApp::Windsurf,
    ];

    fn name(self) -> &'static str {
        match self {
            AiApp::ClaudeDesktop => "Claude Desktop",
            AiApp::Codex => "Codex",
            AiApp::Copilot => "GitHub Copilot",
            AiApp::Cursor => "Cursor",
            AiApp::GeminiCli => "Gemini CLI",
            AiApp::Windsurf => "Windsurf",
        }
    }

    /// `None` when it has never run on this machine.
    fn settings_file(self) -> Option<PathBuf> {
        let at_home = |folder: &str| Some(dirs::home_dir()?.join(folder));
        let named = |variable: &str| std::env::var_os(variable).map(PathBuf::from);
        let (folder, file) = match self {
            AiApp::ClaudeDesktop => (
                dirs::config_dir().map(|folder| folder.join("Claude")),
                "claude_desktop_config.json",
            ),
            AiApp::Codex => (named("CODEX_HOME").or_else(|| at_home(".codex")), "config.toml"),
            AiApp::Copilot => (
                named("COPILOT_HOME").or_else(|| at_home(".copilot")),
                "mcp-config.json",
            ),
            AiApp::Cursor => (at_home(".cursor"), "mcp.json"),
            AiApp::GeminiCli => (at_home(".gemini"), "settings.json"),
            AiApp::Windsurf => (at_home(".codeium/windsurf"), "mcp_config.json"),
        };
        let folder = folder.filter(|folder| folder.is_dir())?;
        Some(folder.join(file))
    }

    fn entry(self, program: &str) -> Value {
        match self {
            AiApp::Copilot => {
                json!({ "type": "stdio", "command": program, "args": [], "tools": ["*"] })
            }
            _ => entry(program),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct KnownApp {
    pub app: AiApp,
    pub name: &'static str,
    /// Whether it has run on this machine. Only then it can be connected.
    pub is_here: bool,
    pub is_connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AiApps {
    /// The program of the server, which an AI app starts itself.
    pub program: String,
    /// What most AI apps take in their settings.
    pub settings: String,
    pub known: Vec<KnownApp>,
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
        let known = AiApp::ALL.into_iter().map(|app| {
            let file = app.settings_file();
            let settings = file.as_ref().and_then(|file| Settings::read(file).ok());
            let command = settings.and_then(|settings| settings.command());
            KnownApp {
                app,
                name: app.name(),
                is_here: file.is_some(),
                is_connected: command.as_ref() == Some(&program),
            }
        });
        let settings = json!({ SERVERS: { NAME: entry(&program) } });
        Ok(AiApps {
            known: known.collect(),
            settings: serde_json::to_string_pretty(&settings)?,
            program,
        })
    }

    /// Writes the server into the settings of an AI app, or takes it out. The other settings stay,
    /// and a copy from before the first change lies beside them. The AI app reads them when it
    /// starts.
    pub fn connect(&self, app: AiApp, is_connected: bool) -> Result<(), CoreError> {
        let program = self.program()?;
        let path = app
            .settings_file()
            .ok_or_else(|| CoreError::InvalidInput(format!("{} is not here", app.name())))?;
        let mut settings = Settings::read(&path)?;
        // The file may be a link into a folder where the user keeps all settings.
        let path = path.canonicalize().unwrap_or(path);
        let extension = path.extension().unwrap_or_default().to_string_lossy();
        let before = path.with_extension(format!("before-underscore.{extension}"));
        if path.is_file() && !before.exists() {
            std::fs::copy(&path, &before).map_err(|e| io_at(&before, e))?;
        }
        let entry = is_connected.then(|| app.entry(&program));
        settings.put(entry).ok_or_else(|| unreadable(&path))?;
        // Keys of the user may stand in it, so it stays as closed to others as it was.
        let permissions = std::fs::metadata(&path).map(|file| file.permissions());
        atomic_write(&path, settings.written()?.as_bytes())?;
        match permissions {
            Ok(same) => std::fs::set_permissions(&path, same).map_err(|e| io_at(&path, e)),
            Err(_) => Ok(()),
        }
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

fn unreadable(path: &Path) -> CoreError {
    CoreError::InvalidInput(format!("{} cannot be read", path.display()))
}

enum Settings {
    Json(Map<String, Value>),
    /// Of Codex.
    Toml(Box<DocumentMut>),
}

const TOML_SERVERS: &str = "mcp_servers";

impl Settings {
    /// Empty when there is no such file. Fails instead of losing what cannot be read.
    fn read(path: &Path) -> Result<Settings, CoreError> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(io_at(path, e)),
        };
        if path.extension().is_some_and(|extension| extension == "toml") {
            let settings = text.parse().map_err(|_| unreadable(path))?;
            return Ok(Settings::Toml(Box::new(settings)));
        }
        if text.trim().is_empty() {
            return Ok(Settings::Json(Map::new()));
        }
        match serde_json::from_str(&text) {
            Ok(Value::Object(settings)) => Ok(Settings::Json(settings)),
            _ => Err(unreadable(path)),
        }
    }

    /// The program that the AI app starts for this server.
    fn command(&self) -> Option<String> {
        let command = match self {
            Settings::Json(all) => all.get(SERVERS)?.get(NAME)?.get("command")?.as_str(),
            Settings::Toml(all) => all.get(TOML_SERVERS)?.get(NAME)?.get("command")?.as_str(),
        };
        command.map(str::to_owned)
    }

    /// Takes the server out without an entry. `None` when the place for servers holds something
    /// else.
    fn put(&mut self, entry: Option<Value>) -> Option<()> {
        match self {
            Settings::Json(all) => {
                let servers = all.entry(SERVERS).or_insert_with(|| json!({}));
                let servers = servers.as_object_mut()?;
                match entry {
                    Some(entry) => servers.insert(NAME.to_owned(), entry),
                    None => servers.remove(NAME),
                };
            }
            Settings::Toml(all) => {
                let mut none = Table::new();
                none.set_implicit(true);
                let servers = all.entry(TOML_SERVERS).or_insert(Item::Table(none));
                let servers = servers.as_table_like_mut()?;
                match entry {
                    Some(entry) => {
                        let mut table = Table::new();
                        table["command"] = value(entry["command"].as_str()?);
                        table["args"] = value(Array::new());
                        servers.insert(NAME, Item::Table(table));
                    }
                    None => {
                        servers.remove(NAME);
                    }
                }
            }
        }
        Some(())
    }

    fn written(&self) -> Result<String, CoreError> {
        Ok(match self {
            Settings::Json(all) => serde_json::to_string_pretty(all)?,
            Settings::Toml(all) => all.to_string(),
        })
    }
}
