//! What is asked of a PDF.

use super::apart::{answer, Answer, Task};
use super::engine::{self, page_of, pdf_err};
use super::render::{self, Drawn};
use super::text::{self, Letter, PackedLines};
use crate::error::{io_at, CoreError};
use crate::export::WriteCopy;
use crate::extraction::structure::{self, Bookmark, StoredIds, Structure};
use crate::geometry::{Bounds, PageSize};
use serde::{Deserialize, Serialize};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// 300 dots per inch, the usual resolution of a scan for OCR.
const OCR_SCALE: f64 = 300.0 / 72.0;
/// The longer side of an A3 page at that scale, in pixels. A poster would take gigabytes.
const OCR_LONGEST: f64 = 4961.0;

macro_rules! tasks {
    ($($task:ident),* $(,)?) => {
        #[derive(Serialize, Deserialize)]
        pub(crate) enum Any {
            $($task($task)),*
        }

        $(impl From<$task> for Any {
            fn from(task: $task) -> Any {
                Any::$task(task)
            }
        })*

        pub(super) fn do_any(task: Any, to: &mut impl Write) -> io::Result<()> {
            match task {
                $(Any::$task(task) => answer(task, to)),*
            }
        }
    };
}

tasks!(
    Check,
    PageSizes,
    PageCount,
    PictureSize,
    DrawPage,
    RegionSize,
    DrawRegion,
    OcrSize,
    DrawShades,
    Lines,
    Letters,
    UnknownLetters,
    ReadStructure,
    ReadBookmarks,
    ReadIds,
    WriteCopy,
);

impl Answer for () {}
impl Answer for i32 {}
impl Answer for (u32, u32) {}
impl Answer for (f64, u32, u32) {}
impl Answer for Vec<PageSize> {}
impl Answer for Vec<Letter> {}
impl Answer for Vec<Bookmark> {}
impl Answer for Structure {}
impl Answer for StoredIds {}
impl Answer for PackedLines {
    fn raw(&mut self) -> Option<&mut Vec<u8>> {
        Some(&mut self.0)
    }
}
impl Answer for Drawn {
    fn shared(&self) -> Option<usize> {
        self.shared
    }

    fn raw(&mut self) -> Option<&mut Vec<u8>> {
        Some(&mut self.pixels)
    }
}

/// Fails when the pages of a PDF cannot be shown. The file does not stay open.
#[derive(Serialize, Deserialize)]
pub(crate) struct Check {
    pub path: PathBuf,
}

impl Task for Check {
    type Answer = ();

    fn run(self) -> Result<(), CoreError> {
        engine::with_pdfium(|pdfium| {
            let document = pdfium
                .load_pdf_from_file(&self.path, None)
                .map_err(|e| engine::load_err(&self.path, e))?;
            document.pages().page_sizes().map_err(pdf_err)?;
            Ok(())
        })
    }
}

/// Every page's size in PDF points, 1-based and in order: the page list document space is
/// built from.
#[derive(Serialize, Deserialize)]
pub(crate) struct PageSizes {
    pub path: PathBuf,
}

impl Task for PageSizes {
    type Answer = Vec<PageSize>;

    fn run(self) -> Result<Vec<PageSize>, CoreError> {
        engine::with_document(&self.path, |document| {
            let sizes = document.pages().page_sizes().map_err(pdf_err)?;
            Ok((1..)
                .zip(sizes)
                .map(|(page, size)| PageSize {
                    page,
                    width: size.width().value as f64,
                    height: size.height().value as f64,
                })
                .collect())
        })
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PageCount {
    pub path: PathBuf,
}

impl Task for PageCount {
    type Answer = i32;

    fn run(self) -> Result<i32, CoreError> {
        engine::with_document(&self.path, |document| Ok(document.pages().len()))
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PictureSize {
    pub path: PathBuf,
    pub page: i32,
    pub scale: f64,
}

impl Task for PictureSize {
    type Answer = (u32, u32);

    fn run(self) -> Result<(u32, u32), CoreError> {
        engine::with_document(&self.path, |document| {
            render::picture_size(document, self.page, self.scale)
        })
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct DrawPage {
    pub path: PathBuf,
    pub page: i32,
    pub scale: f64,
}

impl Task for DrawPage {
    type Answer = Drawn;

    fn run(self) -> Result<Drawn, CoreError> {
        engine::with_document_at(&self.path, self.scale, |document| {
            render::render_page(document, self.page, self.scale)
        })
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct RegionSize {
    pub path: PathBuf,
    pub page: i32,
    pub region: Bounds,
    pub scale: f64,
}

impl Task for RegionSize {
    type Answer = (u32, u32);

    fn run(self) -> Result<(u32, u32), CoreError> {
        engine::with_document(&self.path, |document| {
            render::region_size(document, self.page, self.region, self.scale)
        })
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct DrawRegion {
    pub path: PathBuf,
    pub page: i32,
    pub region: Bounds,
    pub scale: f64,
}

impl Task for DrawRegion {
    type Answer = Drawn;

    fn run(self) -> Result<Drawn, CoreError> {
        engine::with_document_at(&self.path, self.scale, |document| {
            render::render_region(document, self.page, self.region, self.scale)
        })
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

/// How many pixels a point has in a picture for OCR, and the width and height of that picture.
#[derive(Serialize, Deserialize)]
pub(crate) struct OcrSize {
    pub path: PathBuf,
    pub page: i32,
}

impl Task for OcrSize {
    type Answer = (f64, u32, u32);

    fn run(self) -> Result<(f64, u32, u32), CoreError> {
        engine::with_document(&self.path, |document| {
            let size = page_of(document, self.page)?;
            let longest = size.width().value.max(size.height().value) as f64;
            let scale = OCR_SCALE.min(OCR_LONGEST / longest);
            let (width, height) = render::picture_size(document, self.page, scale)?;
            Ok((scale, width, height))
        })
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

/// The next band of a page in shades of gray, one byte a pixel, from the row `top` on. Goes on with
/// the document as [`OcrSize`] opened it.
#[derive(Serialize, Deserialize)]
pub(crate) struct DrawShades {
    pub path: PathBuf,
    pub page: i32,
    pub scale: f64,
    pub top: u32,
}

impl Task for DrawShades {
    type Answer = Drawn;

    fn run(self) -> Result<Drawn, CoreError> {
        engine::with_same_document(&self.path, |document| {
            render::band_shades(document, self.page, self.scale, self.top)
        })
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

/// The lines that the PDF itself has on a page.
#[derive(Serialize, Deserialize)]
pub(crate) struct Lines {
    pub path: PathBuf,
    pub page: i32,
    /// Whether it goes on with the document as the task before it opened it.
    pub is_next: bool,
}

impl Task for Lines {
    type Answer = PackedLines;

    fn run(self) -> Result<PackedLines, CoreError> {
        let lines = match self.is_next {
            true => engine::with_same_document(&self.path, |document| {
                text::page_text_lines(document, self.page)
            }),
            false => engine::with_document(&self.path, |document| {
                text::page_text_lines(document, self.page)
            }),
        };
        Ok(PackedLines::of(&lines?))
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

/// The letters that the PDF itself has on a page.
#[derive(Serialize, Deserialize)]
pub(crate) struct Letters {
    pub path: PathBuf,
    pub page: i32,
}

impl Task for Letters {
    type Answer = Vec<Letter>;

    fn run(self) -> Result<Vec<Letter>, CoreError> {
        engine::with_document(&self.path, |document| {
            text::page_letters(document, self.page)
        })
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct UnknownLetters {
    pub path: PathBuf,
    /// `None` for all.
    pub page: Option<i32>,
}

impl Task for UnknownLetters {
    type Answer = (u32, u32);

    fn run(self) -> Result<(u32, u32), CoreError> {
        let pdf = std::fs::read(&self.path).map_err(|e| io_at(&self.path, e))?;
        engine::with_pdfium(|pdfium| Ok(text::unknown_letters(pdfium, &pdf, self.page)))
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct ReadStructure {
    pub path: PathBuf,
}

impl Task for ReadStructure {
    type Answer = Structure;

    fn run(self) -> Result<Structure, CoreError> {
        structure::read(&self.path)
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

/// Only the bookmarks, which takes a small part of the time of [`ReadStructure`].
#[derive(Serialize, Deserialize)]
pub(crate) struct ReadBookmarks {
    pub path: PathBuf,
}

impl Task for ReadBookmarks {
    type Answer = Vec<Bookmark>;

    fn run(self) -> Result<Vec<Bookmark>, CoreError> {
        structure::read_bookmarks(&self.path)
    }

    fn paper(&self) -> Option<&Path> {
        Some(&self.path)
    }
}

/// Only the identifiers a PDF carries about itself.
#[derive(Serialize, Deserialize)]
pub(crate) struct ReadIds {
    pub path: PathBuf,
}

impl Task for ReadIds {
    type Answer = StoredIds;

    fn run(self) -> Result<StoredIds, CoreError> {
        structure::read_ids(&self.path)
    }
}
