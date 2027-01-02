//! Every capability of Underscore behind one interface, with no knowledge of the UI or of Tauri.

pub mod address;
pub mod ai_apps;
pub mod api_use;
pub mod apis;
pub mod arxiv;
pub mod background;
pub mod credentials;
pub mod details;
pub mod error;
pub mod export;
pub mod extraction;
pub mod find;
pub mod geometry;
pub mod graph;
pub mod identifiers;
pub mod links;
pub mod marks;
pub mod mcp;
pub mod notion;
pub mod oa;
pub mod ocr;
pub mod openalex;
pub mod paper_key;
pub mod papers;
pub mod pdf;
pub mod projects;
pub mod references;
pub mod secret;
pub mod semantic_scholar;
pub mod settings;
pub mod store;
pub mod tags;
pub(crate) mod turn;
pub mod undo;
pub(crate) mod util;
pub(crate) mod venues;
pub mod vocabulary;

mod facade;

pub use error::{CoreError, ErrorDto};
pub use facade::{Config, Core, FolderChoice, Location, Models};
