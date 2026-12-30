//! Pages and regions of pages as pictures.

use super::engine::{page_of, pdf_err};
use crate::error::CoreError;
use crate::geometry::Bounds;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::codecs::qoi::{QoiDecoder, QoiEncoder};
use image::{ExtendedColorType, GrayImage, ImageDecoder, ImageEncoder, RgbaImage};
use pdfium_render::prelude::*;
use serde::{Deserialize, Serialize};
use std::io::Cursor;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RenderedImage {
    pub width_px: u32,
    pub height_px: u32,
    #[serde(with = "crate::util::b64")]
    pub png: Vec<u8>,
}

fn check_scale(scale: f64) -> Result<f32, CoreError> {
    if scale.is_finite() && scale > 0.0 && scale <= 64.0 {
        Ok(scale as f32)
    } else {
        Err(CoreError::InvalidInput(format!(
            "render scale {scale} is not in (0, 64]"
        )))
    }
}

/// The bytes of a pixel: red, green, blue and how much shows through.
const PIXEL: usize = 4;

/// What PDFium drew. Encoding it takes a while and does not need PDFium.
pub(crate) struct Drawn {
    width_px: u32,
    height_px: u32,
    pixels: Vec<u8>,
}

impl Drawn {
    /// Draws into a buffer of its own, as the one of PDFium would have to be copied.
    fn of(
        page: &PdfPage<'_>,
        config: &PdfRenderConfig,
        width: f32,
        height: f32,
    ) -> Result<Drawn, CoreError> {
        let mut pixels = vec![0; width as usize * height as usize * PIXEL];
        draw(page, config, width, height, &mut pixels)?;
        Ok(Drawn {
            width_px: width as u32,
            height_px: height as u32,
            pixels,
        })
    }

    pub(crate) fn encode(&self) -> Result<RenderedImage, CoreError> {
        encode(&self.pixels, self.width_px, self.height_px)
    }

    pub(crate) fn pack(&self) -> Result<Vec<u8>, CoreError> {
        pack(&self.pixels, self.width_px, self.height_px)
    }
}

fn draw(
    page: &PdfPage<'_>,
    config: &PdfRenderConfig,
    width: f32,
    height: f32,
    pixels: &mut [u8],
) -> Result<(), CoreError> {
    let format = PdfBitmapFormat::BGRA;
    let mut bitmap = PdfBitmap::from_bytes(width as Pixels, height as Pixels, format, pixels)
        .map_err(pdf_err)?;
    page.render_into_bitmap_with_config(&mut bitmap, config)
        .map_err(pdf_err)
}

fn has_color(pixels: &[u8]) -> bool {
    // In pieces, which the processor compares at once, unlike pixels that could each be the last.
    pixels.chunks(PIXEL * 1024).any(|piece| {
        let differs = |p: &[u8]| (p[0] ^ p[1]) | (p[1] ^ p[2]);
        let all = piece.chunks_exact(PIXEL);
        all.fold(0, |found, pixel| found | differs(pixel)) != 0
    })
}

fn first_of_each<const BYTES: usize>(pixels: &[u8]) -> Vec<u8> {
    let mut first = vec![0; pixels.len() / PIXEL * BYTES];
    let pairs = first
        .chunks_exact_mut(BYTES)
        .zip(pixels.chunks_exact(PIXEL));
    pairs.for_each(|(first, pixel)| first.copy_from_slice(&pixel[..BYTES]));
    first
}

/// A PNG of raw pixels, as they come from `draw`.
fn encode(pixels: &[u8], width_px: u32, height_px: u32) -> Result<RenderedImage, CoreError> {
    // A page is drawn on white, so nothing of it shows through.
    // Without colour one byte says it all, and the picture gets to the screen in less time.
    let (pixels, color) = match has_color(pixels) {
        true => (first_of_each::<3>(pixels), ExtendedColorType::Rgb8),
        false => (first_of_each::<1>(pixels), ExtendedColorType::L8),
    };
    let mut png = Vec::new();
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Up)
        .write_image(&pixels, width_px, height_px, color)
        .map_err(|e| CoreError::Pdf(e.to_string()))?;
    Ok(RenderedImage {
        width_px,
        height_px,
        png,
    })
}

fn image_err(e: image::ImageError) -> CoreError {
    CoreError::Pdf(e.to_string())
}

/// Raw pixels as a QOI, which is unpacked in a quarter of the time of a PNG and mostly smaller.
pub(crate) fn pack(pixels: &[u8], width_px: u32, height_px: u32) -> Result<Vec<u8>, CoreError> {
    let mut qoi = Vec::new();
    QoiEncoder::new(&mut qoi)
        .write_image(pixels, width_px, height_px, ExtendedColorType::Rgba8)
        .map_err(image_err)?;
    Ok(qoi)
}

/// Fills `pixels` with what [`pack`] was given. Fails with `InvalidInput` when they are not as many.
pub(crate) fn unpack(qoi: &[u8], pixels: &mut [u8]) -> Result<(), CoreError> {
    let decoder = QoiDecoder::new(Cursor::new(qoi)).map_err(image_err)?;
    let (width, height) = decoder.dimensions();
    require_size(pixels, width, height)?;
    decoder.read_image(pixels).map_err(image_err)
}

/// Width and height in pixels of a page at `scale`, without reading the page.
pub(crate) fn picture_size(
    document: &PdfDocument<'_>,
    page_number: i32,
    scale: f64,
) -> Result<(u32, u32), CoreError> {
    let scale = check_scale(scale)?;
    let size = document.pages().page_size(page_number - 1);
    let size = size.map_err(pdf_err)?;
    let pixels = |points: PdfPoints| (points.value * scale).round() as u32;
    Ok((pixels(size.width()), pixels(size.height())))
}

fn require_size(pixels: &[u8], width: u32, height: u32) -> Result<(), CoreError> {
    if pixels.len() == width as usize * height as usize * PIXEL {
        return Ok(());
    }
    Err(CoreError::InvalidInput(format!(
        "{} bytes are not the size of a picture of {width} x {height}",
        pixels.len()
    )))
}

/// Draws a page into memory of the size that [`picture_size`] tells, four bytes a pixel.
pub(crate) fn render_page_into(
    document: &PdfDocument<'_>,
    page_number: i32,
    scale: f64,
    pixels: &mut [u8],
) -> Result<(), CoreError> {
    let scale = check_scale(scale)?;
    let page = page_of(document, page_number)?;
    let (width, height) = size_of(&page, scale);
    require_size(pixels, width as u32, height as u32)?;
    let config = PdfRenderConfig::new()
        .scale_page_by_factor(scale)
        .set_reverse_byte_order(true);
    draw(&page, &config, width, height, pixels)
}

fn size_of(page: &PdfPage<'_>, scale: f32) -> (f32, f32) {
    let pixels = |points: PdfPoints| (points.value * scale).round();
    (pixels(page.width()), pixels(page.height()))
}

/// How many rows of a page are drawn for OCR at once. A page that comes onto the screen waits for
/// one band, not for the whole page.
const BAND: u32 = 400;

/// The next band of a page in shades of gray, from the row `top` on.
pub(crate) fn band_shades(
    document: &PdfDocument<'_>,
    page_number: i32,
    scale: f64,
    top: u32,
) -> Result<GrayImage, CoreError> {
    let scale = check_scale(scale)?;
    let page = page_of(document, page_number)?;
    let (width, height) = size_of(&page, scale);
    let area = Area {
        x: 0.0,
        y: top as f32,
        w: width,
        h: (height - top as f32).min(BAND as f32),
    };
    let drawn = Drawn::of(&page, &area.config(scale), area.w, area.h)?;
    let picture = RgbaImage::from_raw(drawn.width_px, drawn.height_px, drawn.pixels);
    let picture = picture.ok_or_else(|| CoreError::Pdf("the picture is incomplete".to_owned()))?;
    Ok(image::imageops::grayscale(&picture))
}

pub(crate) fn render_page(
    document: &PdfDocument<'_>,
    page_number: i32,
    scale: f64,
) -> Result<Drawn, CoreError> {
    let scale = check_scale(scale)?;
    let page = page_of(document, page_number)?;
    let config = PdfRenderConfig::new()
        .scale_page_by_factor(scale)
        .set_reverse_byte_order(true);
    let (width, height) = size_of(&page, scale);
    Drawn::of(&page, &config, width, height)
}

/// Where a region lies in the picture of its page, in whole pixels.
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Area {
    fn of(region: Bounds, scale: f32, (page_w, page_h): (f32, f32)) -> Result<Area, CoreError> {
        if !region.is_finite() {
            return Err(CoreError::InvalidInput(
                "the capture region is not finite".to_owned(),
            ));
        }
        let pixels = |points: f64| (points as f32 * scale).round();
        let (x, y) = (pixels(region.x), pixels(region.y));
        let (w, h) = (pixels(region.w), pixels(region.h));
        if !(w >= 1.0 && h >= 1.0) {
            return Err(CoreError::InvalidInput(format!(
                "the capture region has no pixels at scale {scale}"
            )));
        }
        if x < 0.0 || y < 0.0 || x + w > page_w || y + h > page_h {
            return Err(CoreError::InvalidInput(
                "the capture region lies outside its page".to_owned(),
            ));
        }
        Ok(Area { x, y, w, h })
    }

    fn config(&self, scale: f32) -> PdfRenderConfig {
        PdfRenderConfig::new()
            .scale_page_by_factor(scale)
            .set_reverse_byte_order(true)
            .set_origin(-(self.x as Pixels), -(self.y as Pixels))
    }
}

/// Width and height in pixels of a region at `scale`, without reading the page.
pub(crate) fn region_size(
    document: &PdfDocument<'_>,
    page_number: i32,
    region: Bounds,
    scale: f64,
) -> Result<(u32, u32), CoreError> {
    let (width, height) = picture_size(document, page_number, scale)?;
    let page = (width as f32, height as f32);
    let area = Area::of(region, check_scale(scale)?, page)?;
    Ok((area.w as u32, area.h as u32))
}

pub(crate) fn render_region(
    document: &PdfDocument<'_>,
    page_number: i32,
    region: Bounds,
    scale: f64,
) -> Result<Drawn, CoreError> {
    let scale = check_scale(scale)?;
    let page = page_of(document, page_number)?;
    let area = Area::of(region, scale, size_of(&page, scale))?;
    Drawn::of(&page, &area.config(scale), area.w, area.h)
}

/// Draws a region into memory of the size that [`region_size`] tells, four bytes a pixel.
pub(crate) fn render_region_into(
    document: &PdfDocument<'_>,
    page_number: i32,
    region: Bounds,
    scale: f64,
    pixels: &mut [u8],
) -> Result<(), CoreError> {
    let scale = check_scale(scale)?;
    let page = page_of(document, page_number)?;
    let area = Area::of(region, scale, size_of(&page, scale))?;
    require_size(pixels, area.w as u32, area.h as u32)?;
    draw(&page, &area.config(scale), area.w, area.h, pixels)
}
