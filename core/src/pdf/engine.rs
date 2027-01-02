//! PDFium is bound once per process and every load-and-work sequence runs under one lock on a
//! blocking thread, because the library is not safe across concurrent documents.

use super::unfinished::reading;
use crate::error::{io_at, CoreError};
use pdfium_render::prelude::*;
use std::collections::VecDeque;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

const LIB_ENV: &str = "PDFIUM_DYNAMIC_LIB_PATH";

static BUNDLED_DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
static PDFIUM: OnceLock<Result<Pdfium, String>> = OnceLock::new();
pub(crate) static PDF_LOCK: Mutex<()> = Mutex::new(());
/// The paper on the screen, and one that is read in the background.
const KEPT: usize = 2;
/// The documents used last. PDFium keeps the fonts it has read for as long as a document is open.
static OPEN: Mutex<VecDeque<OpenDocument>> = Mutex::new(VecDeque::new());

struct OpenDocument {
    path: PathBuf,
    modified: SystemTime,
    size: u64,
    document: PdfDocument<'static>,
    /// The scale it was last drawn at.
    scale: Option<f64>,
}

impl OpenDocument {
    /// Reads the whole file, because Windows does not rename or delete one that stays open.
    fn read(path: &Path) -> Result<OpenDocument, CoreError> {
        let about = std::fs::metadata(path).map_err(|e| io_at(path, e))?;
        let bytes = std::fs::read(path).map_err(|e| io_at(path, e))?;
        Ok(OpenDocument {
            path: path.to_owned(),
            modified: about.modified()?,
            size: about.len(),
            document: pdfium()?
                .load_pdf_from_byte_vec(bytes, None)
                .map_err(|e| load_err(path, e))?,
            scale: None,
        })
    }

    fn is_current(&self) -> bool {
        std::fs::metadata(&self.path).is_ok_and(|about| {
            about.len() == self.size && about.modified().is_ok_and(|at| at == self.modified)
        })
    }
}

pub(crate) fn configure(bundled_dir: Option<PathBuf>) {
    let _ = BUNDLED_DIR.set(bundled_dir);
}

fn candidates(lib_name: &OsStr) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(Some(dir)) = BUNDLED_DIR.get() {
        out.push(dir.join(lib_name));
    }
    if let Ok(path) = std::env::var(LIB_ENV) {
        if !path.trim().is_empty() {
            out.push(PathBuf::from(path.trim()));
        }
    }
    if let Some(home) = dirs::home_dir() {
        out.push(home.join(".local").join("lib").join(lib_name));
    }
    out
}

pub(crate) fn pdfium() -> Result<&'static Pdfium, CoreError> {
    PDFIUM
        .get_or_init(|| {
            let lib_name = Pdfium::pdfium_platform_library_name();
            let candidates = candidates(&lib_name);
            let path = candidates
                .iter()
                .find(|p| p.exists())
                .or(candidates.last())
                .ok_or_else(|| format!("no candidate path for {}", lib_name.to_string_lossy()))?;
            let bindings = Pdfium::bind_to_library(path)
                .map_err(|e| format!("PDFium could not be loaded from {}: {e}", path.display()))?;
            Ok(Pdfium::new(bindings))
        })
        .as_ref()
        .map_err(|e| CoreError::Pdf(e.clone()))
}

pub(crate) fn pdf_err(e: PdfiumError) -> CoreError {
    CoreError::Pdf(e.to_string())
}

/// Why a file could not be opened as a PDF.
pub(crate) fn load_err(path: &Path, e: PdfiumError) -> CoreError {
    let path = path.display().to_string();
    match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::FormatError) => {
            CoreError::UnreadablePdf(path)
        }
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            CoreError::LockedPdf(path)
        }
        e => CoreError::Pdf(format!("{path}: {e}")),
    }
}

pub(crate) async fn with_document<T, F>(path: PathBuf, f: F) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce(&PdfDocument<'static>) -> Result<T, CoreError> + Send + 'static,
{
    with_open(path, None, true, f).await
}

/// For the next part of a reading that began with [`with_document`]. It goes on with the document as
/// it was opened, without another look at the file, which takes Windows long.
pub(crate) async fn with_same_document<T, F>(path: PathBuf, f: F) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce(&PdfDocument<'static>) -> Result<T, CoreError> + Send + 'static,
{
    with_open(path, None, false, f).await
}

/// For drawing at a scale. PDFium keeps every letter it drew at any scale for as long as the
/// document is open, so one that was drawn at another scale is opened anew.
pub(crate) async fn with_document_at<T, F>(path: PathBuf, scale: f64, f: F) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce(&PdfDocument<'static>) -> Result<T, CoreError> + Send + 'static,
{
    with_open(path, Some(scale), true, f).await
}

async fn with_open<T, F>(
    path: PathBuf,
    scale: Option<f64>,
    looks_at_file: bool,
    f: F,
) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce(&PdfDocument<'static>) -> Result<T, CoreError> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let _guard = PDF_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        let mut open = OPEN.lock().unwrap_or_else(|p| p.into_inner());
        if looks_at_file {
            open.retain(OpenDocument::is_current);
        }
        reading(&path.clone(), || {
            let used = match open.iter().position(|kept| kept.path == path) {
                Some(at) => open.remove(at),
                None => None,
            };
            let is_other =
                |kept: &OpenDocument| scale.is_some() && ![None, scale].contains(&kept.scale);
            let mut used = match used.filter(|kept| !is_other(kept)) {
                Some(used) => used,
                None => OpenDocument::read(&path)?,
            };
            used.scale = scale.or(used.scale);
            open.truncate(KEPT - 1);
            open.push_front(used);
            f(&open[0].document)
        })
    })
    .await
    .unwrap_or_else(|e| Err(CoreError::Pdf(format!("the PDF task failed: {e}"))))
}

pub(crate) async fn blocking<T, F>(f: F) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce(&'static Pdfium) -> Result<T, CoreError> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let pdfium = pdfium()?;
        let _guard = PDF_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        f(pdfium)
    })
    .await
    .unwrap_or_else(|e| Err(CoreError::Pdf(format!("the PDF task failed: {e}"))))
}

/// Runs `f` while PDFium has no file open. Windows neither renames nor deletes an open file.
pub(crate) async fn with_files_closed<T, F>(f: F) -> Result<T, CoreError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, CoreError> + Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let _guard = PDF_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        f()
    })
    .await
    .unwrap_or_else(|e| Err(CoreError::Io(e.to_string())))
}

pub(crate) fn page_of<'a>(document: &PdfDocument<'a>, page: i32) -> Result<PdfPage<'a>, CoreError> {
    if page < 1 {
        return Err(CoreError::InvalidInput(format!(
            "page {page} is not 1-based"
        )));
    }
    let count = document.pages().len();
    if page > count {
        return Err(CoreError::InvalidInput(format!(
            "page {page} is beyond the document's {count} pages"
        )));
    }
    document.pages().get(page - 1).map_err(pdf_err)
}
