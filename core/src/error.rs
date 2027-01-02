use serde::Serialize;
use std::collections::BTreeMap;

/// Every failure the interface can report. The variant is the machine-readable part; the
/// message is for a person and never carries a secret.
#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("no papers folder has been chosen yet")]
    NoLibrary,
    #[error("{0}")]
    InvalidInput(String),
    #[error("A title cannot be blank.")]
    BlankTitle,
    #[error("{0}")]
    InvalidYear(String),
    #[error("This is no DOI.")]
    InvalidDoi,
    #[error("This is no arXiv id.")]
    InvalidArxivId,
    #[error("This is no OpenAlex Work ID.")]
    InvalidWorkId,
    #[error("Another paper in the library is this work already.")]
    DuplicateWork,
    #[error("There is a tag of this name already.")]
    DuplicateTag,
    #[error("no copy of {0} is on this device")]
    NotHeld(String),
    #[error("no DOI, arXiv id or Work ID is given at {0}")]
    UnidentifiedAddress(String),
    #[error("OpenAlex has no work for {0}")]
    UnknownWork(String),
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Store(String),
    #[error("another program is using the library, try again in a moment")]
    StoreBusy,
    #[error("{0}")]
    Pdf(String),
    #[error("{0} is not a PDF that can be read")]
    UnreadablePdf(String),
    #[error("{0} is locked with a password")]
    LockedPdf(String),
    #[error("no page of {0} has a letter, it may be a scan")]
    NoText(String),
    #[error("the page could not be read: {0}")]
    Ocr(String),
    #[error("Hugging Face has no public repository {0}")]
    UnknownRepository(String),
    #[error("{0} has no model in the format ONNX")]
    NoOnnxModel(String),
    #[error("{0}")]
    IncompleteModel(String),
    #[error("the model does not work here: {0}")]
    UnusableModel(String),
    #[error("{0}")]
    Credential(String),
    #[error("no OpenAlex API key is configured; add your free key in Settings")]
    NoKey,
    #[error("{0} rejected the API key; check it in Settings")]
    KeyRejected(&'static str),
    #[error("no key for {0} is stored; add it in Settings")]
    NoServiceKey(&'static str),
    #[error("{service} did not translate: {reason}")]
    Translation {
        service: &'static str,
        reason: String,
    },
    #[error("{0}")]
    ExportDestinationIsSource(String),
    #[error("page {page} {reason}; the export was refused rather than placing marks it cannot vouch for")]
    UnsupportedPage { page: i32, reason: String },
    #[error("sticky note {note:?} contains {letter:?} (U+{:04X}), which the font {font} does not have", *letter as u32)]
    MissingLetter {
        note: String,
        letter: char,
        font: String,
    },
    #[error("{0}")]
    Network(String),
    #[error("{0}")]
    OpenAlex(String),
    #[error("{0}")]
    SemanticScholar(String),
    #[error("{0}")]
    Notion(String),
    #[error("the token is of an internal connection; Notion needs a personal access token here")]
    InternalNotionToken,
    #[error("the OpenAlex daily budget is exhausted; it resets at midnight UTC")]
    BudgetExhausted,
    #[error("{0}")]
    Unsupported(String),
    #[error("something of it was changed again since, so it cannot be undone")]
    ChangedSince,
}

impl CoreError {
    pub fn code(&self) -> &'static str {
        match self {
            CoreError::NoLibrary => "no_library",
            CoreError::InvalidInput(_) => "invalid_input",
            CoreError::BlankTitle => "blank_title",
            CoreError::InvalidYear(_) => "invalid_year",
            CoreError::InvalidDoi => "invalid_doi",
            CoreError::InvalidArxivId => "invalid_arxiv_id",
            CoreError::InvalidWorkId => "invalid_work_id",
            CoreError::DuplicateWork => "duplicate_work",
            CoreError::DuplicateTag => "duplicate_tag",
            CoreError::NotHeld(_) => "not_held",
            CoreError::UnidentifiedAddress(_) => "unidentified_address",
            CoreError::UnknownWork(_) => "unknown_work",
            CoreError::Io(_) => "io",
            CoreError::Store(_) => "store",
            CoreError::StoreBusy => "store_busy",
            CoreError::Pdf(_) => "pdf",
            CoreError::UnreadablePdf(_) => "unreadable_pdf",
            CoreError::LockedPdf(_) => "locked_pdf",
            CoreError::NoText(_) => "no_text",
            CoreError::Ocr(_) => "ocr",
            CoreError::UnknownRepository(_) => "unknown_repository",
            CoreError::NoOnnxModel(_) => "no_onnx_model",
            CoreError::IncompleteModel(_) => "incomplete_model",
            CoreError::UnusableModel(_) => "unusable_model",
            CoreError::Credential(_) => "credential",
            CoreError::NoKey => "no_key",
            CoreError::KeyRejected(_) => "key_rejected",
            CoreError::NoServiceKey(_) => "no_service_key",
            CoreError::Translation { .. } => "translation",
            CoreError::ExportDestinationIsSource(_) => "export_destination_is_source",
            CoreError::UnsupportedPage { .. } => "unsupported_page",
            CoreError::MissingLetter { .. } => "missing_letter",
            CoreError::Network(_) => "network",
            CoreError::OpenAlex(_) => "openalex",
            CoreError::SemanticScholar(_) => "semantic_scholar",
            CoreError::Notion(_) => "notion",
            CoreError::InternalNotionToken => "internal_notion_token",
            CoreError::BudgetExhausted => "budget_exhausted",
            CoreError::Unsupported(_) => "unsupported",
            CoreError::ChangedSince => "changed_since",
        }
    }

    /// What a sentence for the code can name.
    fn values(&self) -> BTreeMap<&'static str, String> {
        match self {
            CoreError::UnknownRepository(name) | CoreError::NoOnnxModel(name) => {
                [("repository", name.clone())].into()
            }
            CoreError::NoServiceKey(service) => [("service", (*service).to_owned())].into(),
            CoreError::Translation { service, reason } => [
                ("service", (*service).to_owned()),
                ("reason", reason.clone()),
            ]
            .into(),
            CoreError::UnsupportedPage { page, .. } => [("page", page.to_string())].into(),
            CoreError::MissingLetter { note, letter, font } => [
                ("note", note.clone()),
                ("letter", letter.to_string()),
                ("code", format!("U+{:04X}", *letter as u32)),
                ("font", font.clone()),
            ]
            .into(),
            _ => BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ErrorDto {
    pub code: String,
    pub message: String,
    pub values: BTreeMap<&'static str, String>,
}

impl From<&CoreError> for ErrorDto {
    fn from(error: &CoreError) -> Self {
        ErrorDto {
            code: error.code().to_owned(),
            message: error.to_string(),
            values: error.values(),
        }
    }
}

impl From<CoreError> for ErrorDto {
    fn from(error: CoreError) -> Self {
        ErrorDto::from(&error)
    }
}

impl From<sqlx::Error> for CoreError {
    fn from(error: sqlx::Error) -> Self {
        // An extended result code of SQLite has the primary one, here SQLITE_BUSY, in its lowest byte.
        let code = error.as_database_error().and_then(|e| e.code());
        match code.and_then(|code| code.parse::<i32>().ok()) {
            Some(code) if code & 0xff == 5 => CoreError::StoreBusy,
            _ => CoreError::Store(error.to_string()),
        }
    }
}

impl From<std::io::Error> for CoreError {
    fn from(error: std::io::Error) -> Self {
        CoreError::Io(error.to_string())
    }
}

impl From<serde_json::Error> for CoreError {
    fn from(error: serde_json::Error) -> Self {
        CoreError::Store(format!("stored JSON could not be read: {error}"))
    }
}

pub(crate) fn io_at(path: &std::path::Path, error: std::io::Error) -> CoreError {
    CoreError::Io(format!("{}: {error}", path.display()))
}
