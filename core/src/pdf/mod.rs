//! PDFium behind one lock: page rasters, region rasters and glyph lines of a held paper.

pub(crate) mod engine;
pub mod render;
pub mod text;
pub mod unfinished;

use crate::error::{io_at, CoreError};
use crate::facade::Core;
use crate::geometry::{Bounds, PageSize};
use crate::papers::keys::Keys;
use image::GrayImage;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;
use tokio::sync::OwnedRwLockReadGuard;

use render::Drawn;
pub use render::RenderedImage;
pub use text::{Glyph, TextLine};

/// Every page's size in PDF points, 1-based and in order: the page list document space is
/// built from.
pub(crate) async fn page_sizes_of(path: PathBuf) -> Result<Vec<PageSize>, CoreError> {
    engine::with_document(path, |document| {
        let sizes = document.pages().page_sizes().map_err(engine::pdf_err)?;
        Ok((1..)
            .zip(sizes)
            .map(|(page, size)| PageSize {
                page,
                width: size.width().value as f64,
                height: size.height().value as f64,
            })
            .collect())
    })
    .await
}

/// Fails when the pages of a PDF cannot be shown. The file does not stay open.
pub(crate) async fn check(path: PathBuf) -> Result<(), CoreError> {
    engine::blocking(move |pdfium| {
        let document = pdfium
            .load_pdf_from_file(&path, None)
            .map_err(|e| engine::load_err(&path, e))?;
        document.pages().page_sizes().map_err(engine::pdf_err)?;
        Ok(())
    })
    .await
}

/// 300 dots per inch, the usual resolution of a scan for OCR.
const OCR_SCALE: f64 = 300.0 / 72.0;
/// The longer side of an A3 page at that scale, in pixels. A poster would take gigabytes.
const OCR_LONGEST: f64 = 4961.0;

/// How many pictures of pages stay in memory.
const KEPT_PICTURES: usize = 32;

/// What a picture was drawn from.
#[derive(PartialEq)]
pub(crate) struct Picture {
    path: PathBuf,
    modified: SystemTime,
    page: i32,
    scale: f64,
}

impl Picture {
    fn of(path: &Path, page: i32, scale: f64) -> Result<Picture, CoreError> {
        let about = std::fs::metadata(path).map_err(|e| io_at(path, e))?;
        Ok(Picture {
            path: path.to_owned(),
            modified: about.modified()?,
            page,
            scale,
        })
    }
}

/// The pictures of pages used last, the newest first.
#[derive(Default)]
pub(crate) struct Pictures(VecDeque<(Picture, Arc<Vec<u8>>)>);

impl Pictures {
    fn has(&self, picture: &Picture) -> bool {
        self.0.iter().any(|(kept, _)| kept == picture)
    }

    fn take(&mut self, picture: &Picture) -> Option<Arc<Vec<u8>>> {
        let at = self.0.iter().position(|(kept, _)| kept == picture)?;
        let used = self.0.remove(at)?;
        let found = used.1.clone();
        self.0.push_front(used);
        Some(found)
    }

    fn put(&mut self, picture: Picture, kept: Arc<Vec<u8>>) {
        if !self.has(&picture) {
            self.0.truncate(KEPT_PICTURES - 1);
            self.0.push_front((picture, kept));
        }
    }
}

async fn on_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, CoreError> + Send + 'static,
) -> Result<T, CoreError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| CoreError::Pdf(format!("the PDF task failed: {e}")))?
}

pub struct Pdf<'a> {
    core: &'a Core,
}

impl Core {
    pub fn pdf(&self) -> Pdf<'_> {
        Pdf { core: self }
    }
}

impl Pdf<'_> {
    /// The PDF of a paper, which stays there until the second value is dropped.
    async fn held_path(
        &self,
        paper_key: &str,
    ) -> Result<(PathBuf, OwnedRwLockReadGuard<Keys>), CoreError> {
        let library = self.core.library()?;
        let keys = library.keys.clone().read_owned().await;
        Ok((library.layout.require_held(keys.now(paper_key))?, keys))
    }

    pub async fn page_sizes(&self, paper_key: &str) -> Result<Vec<PageSize>, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        page_sizes_of(path).await
    }

    pub(crate) async fn page_count(&self, paper_key: &str) -> Result<i32, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        engine::with_document(path, |document| Ok(document.pages().len())).await
    }

    /// One page as a PNG at `scale` pixels per PDF point.
    pub async fn render_page(
        &self,
        paper_key: &str,
        page: i32,
        scale: f64,
    ) -> Result<RenderedImage, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        let drawn = engine::with_document_at(path, scale, move |document| {
            render::render_page(document, page, scale)
        });
        let drawn = drawn.await?;
        on_thread(move || drawn.encode()).await
    }

    /// The same as a QOI. The last [`KEPT_PICTURES`] stay, so that a page is not drawn again when
    /// it is scrolled back to.
    pub async fn page_picture(
        &self,
        paper_key: &str,
        page: i32,
        scale: f64,
    ) -> Result<Vec<u8>, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        let picture = Picture::of(&path, page, scale)?;
        let kept = self.core.pictures().take(&picture);
        if let Some(qoi) = kept {
            return Ok(Vec::clone(&qoi));
        }
        let drawn = engine::with_document_at(path, scale, move |document| {
            render::render_page(document, page, scale)
        });
        let drawn = drawn.await?;
        let qoi = Arc::new(on_thread(move || drawn.pack()).await?);
        self.core.pictures().put(picture, qoi.clone());
        Ok(Vec::clone(&qoi))
    }

    /// What [`Self::page_picture`] gives, `None` when the page would have to be drawn.
    pub async fn kept_picture(
        &self,
        paper_key: &str,
        page: i32,
        scale: f64,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        let kept = self.core.pictures().take(&Picture::of(&path, page, scale)?);
        Ok(kept.map(|qoi| Vec::clone(&qoi)))
    }

    /// Width and height in pixels of what [`Self::render_page_into`] draws.
    pub async fn picture_size(
        &self,
        paper_key: &str,
        page: i32,
        scale: f64,
    ) -> Result<(u32, u32), CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        engine::with_document(path, move |document| {
            render::picture_size(document, page, scale)
        })
        .await
    }

    /// Fills `memory` with a page, red, green, blue and alpha of each pixel, row after row, and
    /// gives it back. Fails with `InvalidInput` when it has not four bytes for each pixel of
    /// [`Self::picture_size`].
    pub async fn render_page_into<M>(
        &self,
        paper_key: &str,
        page: i32,
        scale: f64,
        mut memory: M,
    ) -> Result<M, CoreError>
    where
        M: AsMut<[u8]> + Send + 'static,
    {
        let (path, _stays) = self.held_path(paper_key).await?;
        let kept = self.core.pictures().take(&Picture::of(&path, page, scale)?);
        if let Some(qoi) = kept {
            return on_thread(move || {
                render::unpack(&qoi, memory.as_mut())?;
                Ok(memory)
            })
            .await;
        }
        engine::with_document_at(path, scale, move |document| {
            render::render_page_into(document, page, scale, memory.as_mut())?;
            Ok(memory)
        })
        .await
    }

    /// Keeps what [`Self::render_page_into`] drew, so that the page is not drawn again when it is
    /// scrolled back to. The last [`KEPT_PICTURES`] stay.
    pub async fn keep_picture<M>(
        &self,
        paper_key: &str,
        page: i32,
        scale: f64,
        memory: M,
    ) -> Result<(), CoreError>
    where
        M: AsRef<[u8]> + Send + 'static,
    {
        let picture = Picture::of(&self.held_path(paper_key).await?.0, page, scale)?;
        if self.core.pictures().has(&picture) {
            return Ok(());
        }
        let (width, height) = self.picture_size(paper_key, page, scale).await?;
        let qoi = on_thread(move || render::pack(memory.as_ref(), width, height)).await?;
        self.core.pictures().put(picture, Arc::new(qoi));
        Ok(())
    }

    /// A page-local region as a PNG, rendered from the PDF rather than cropped from a raster.
    pub async fn render_region(
        &self,
        paper_key: &str,
        page: i32,
        region: Bounds,
        scale: f64,
    ) -> Result<RenderedImage, CoreError> {
        let drawn = self.drawn_region(paper_key, page, region, scale).await?;
        on_thread(move || drawn.encode()).await
    }

    /// The same as a QOI.
    pub async fn region_picture(
        &self,
        paper_key: &str,
        page: i32,
        region: Bounds,
        scale: f64,
    ) -> Result<Vec<u8>, CoreError> {
        let drawn = self.drawn_region(paper_key, page, region, scale).await?;
        on_thread(move || drawn.pack()).await
    }

    async fn drawn_region(
        &self,
        paper_key: &str,
        page: i32,
        region: Bounds,
        scale: f64,
    ) -> Result<Drawn, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        engine::with_document_at(path, scale, move |document| {
            render::render_region(document, page, region, scale)
        })
        .await
    }

    /// Width and height in pixels of what [`Self::render_region_into`] draws. Fails with
    /// `InvalidInput` when the region has no pixels or lies outside its page.
    pub async fn region_size(
        &self,
        paper_key: &str,
        page: i32,
        region: Bounds,
        scale: f64,
    ) -> Result<(u32, u32), CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        engine::with_document(path, move |document| {
            render::region_size(document, page, region, scale)
        })
        .await
    }

    /// As [`Self::render_page_into`], for a region with the size of [`Self::region_size`].
    pub async fn render_region_into<M>(
        &self,
        paper_key: &str,
        page: i32,
        region: Bounds,
        scale: f64,
        mut memory: M,
    ) -> Result<M, CoreError>
    where
        M: AsMut<[u8]> + Send + 'static,
    {
        let (path, _stays) = self.held_path(paper_key).await?;
        engine::with_document_at(path, scale, move |document| {
            render::render_region_into(document, page, region, scale, memory.as_mut())?;
            Ok(memory)
        })
        .await
    }

    /// The lines of a page. Those of a page without letters are what was read from its picture.
    pub async fn text_lines(&self, paper_key: &str, page: i32) -> Result<Vec<TextLine>, CoreError> {
        let printed = self.printed(paper_key, page).await?;
        match text::has_letters(&printed) {
            true => Ok(printed),
            false => self.core.ocr().lines(paper_key, page).await,
        }
    }

    /// A page as it is read by OCR, and how many pixels a point has in it.
    pub(crate) async fn shades(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<(GrayImage, f64), CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        let (scale, width, height) = engine::with_document(path.clone(), move |document| {
            let size = engine::page_of(document, page)?;
            let longest = size.width().value.max(size.height().value) as f64;
            let scale = OCR_SCALE.min(OCR_LONGEST / longest);
            let (width, height) = render::picture_size(document, page, scale)?;
            Ok((scale, width, height))
        })
        .await?;
        let mut shades = Vec::with_capacity(width as usize * height as usize);
        let mut top = 0;
        while top < height {
            let band = engine::with_same_document(path.clone(), move |document| {
                render::band_shades(document, page, scale, top)
            });
            let band = band.await?;
            top += band.height();
            shades.extend(band.into_raw());
        }
        let picture = GrayImage::from_raw(width, height, shades);
        let picture =
            picture.ok_or_else(|| CoreError::Pdf("the picture is incomplete".to_owned()))?;
        Ok((picture, scale))
    }

    /// The lines that the PDF itself has on a page.
    pub(crate) async fn printed(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<Vec<TextLine>, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        engine::with_document(path, move |document| text::page_text_lines(document, page)).await
    }

    /// The letters that the PDF itself has on a page.
    pub(crate) async fn letters(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<Vec<text::Letter>, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        engine::with_document(path, move |document| text::page_letters(document, page)).await
    }
}
