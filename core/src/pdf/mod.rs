//! Page rasters, region rasters and glyph lines of a held paper.

pub(crate) mod apart;
pub(crate) mod engine;
pub mod render;
mod shared;
pub(crate) mod tasks;
pub mod text;
pub(crate) mod unfinished;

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

pub use apart::begin;
use apart::{ask, ask_into};
use render::Drawn;
pub use render::RenderedImage;
use tasks::{
    DrawPage, DrawRegion, DrawShades, Letters, Lines, OcrSize, PageCount, PageSizes, PictureSize,
    RegionSize, UnknownLetters,
};
pub use text::{Glyph, TextLine};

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
        ask(PageSizes { path }).await
    }

    pub(crate) async fn page_count(&self, paper_key: &str) -> Result<i32, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        ask(PageCount { path }).await
    }

    /// One page as a PNG at `scale` pixels per PDF point.
    pub async fn render_page(
        &self,
        paper_key: &str,
        page: i32,
        scale: f64,
    ) -> Result<RenderedImage, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        let drawn = ask(DrawPage { path, page, scale }).await?;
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
        let drawn = ask(DrawPage { path, page, scale }).await?;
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
        ask(PictureSize { path, page, scale }).await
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
        ask_into(DrawPage { path, page, scale }, memory).await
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
        let task = DrawRegion {
            path,
            page,
            region,
            scale,
        };
        ask(task).await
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
        let task = RegionSize {
            path,
            page,
            region,
            scale,
        };
        ask(task).await
    }

    /// As [`Self::render_page_into`], for a region with the size of [`Self::region_size`].
    pub async fn render_region_into<M>(
        &self,
        paper_key: &str,
        page: i32,
        region: Bounds,
        scale: f64,
        memory: M,
    ) -> Result<M, CoreError>
    where
        M: AsMut<[u8]> + Send + 'static,
    {
        let (path, _stays) = self.held_path(paper_key).await?;
        let task = DrawRegion {
            path,
            page,
            region,
            scale,
        };
        ask_into(task, memory).await
    }

    /// The lines of a page. Those of a page without letters, or whose letters the user does not
    /// want, are what was read from its picture.
    pub async fn text_lines(&self, paper_key: &str, page: i32) -> Result<Vec<TextLine>, CoreError> {
        if let Some(read) = self.core.ocr().lines(paper_key, page).await? {
            return Ok(read);
        }
        let printed = self.printed(paper_key, page).await?;
        Ok(match text::has_letters(&printed) {
            true => printed,
            false => Vec::new(),
        })
    }

    /// Whether the letters of a paper can be seen but not copied, as the PDF does not say of most
    /// which they are. Only looked into when it is so on this page, and not for a page that is read
    /// from its picture.
    pub async fn is_garbled(&self, paper_key: &str, page: i32) -> Result<bool, CoreError> {
        let pages = self.core.ocr().pages(paper_key).await?;
        if pages.iter().any(|read| read.page == page) {
            return Ok(false);
        }
        let (path, _stays) = self.held_path(paper_key).await?;
        // A page of plots can be so in a paper that is not.
        for page in [Some(page), None] {
            let path = path.clone();
            let (unknown, all) = ask(UnknownLetters { path, page }).await?;
            if unknown * 2 <= all {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// A page as it is read by OCR, and how many pixels a point has in it.
    pub(crate) async fn shades(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<(GrayImage, f64), CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        let size = OcrSize {
            path: path.clone(),
            page,
        };
        let (scale, width, height) = ask(size).await?;
        let mut shades = Vec::with_capacity(width as usize * height as usize);
        let mut top = 0;
        while top < height {
            let band = DrawShades {
                path: path.clone(),
                page,
                scale,
                top,
            };
            let band = ask(band).await?;
            top += band.height_px;
            shades.extend(band.pixels);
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
        let task = Lines {
            path,
            page,
            is_next: false,
        };
        ask(task).await?.unpack()
    }

    /// The letters that the PDF itself has on a page.
    pub(crate) async fn letters(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<Vec<text::Letter>, CoreError> {
        let (path, _stays) = self.held_path(paper_key).await?;
        ask(Letters { path, page }).await
    }
}
