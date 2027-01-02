//! Finds the formulas and the figures in the pictures of pages and reads formulas as LaTeX.

use super::about::Timed;
use super::behind;
use super::chosen::{Chosen, How, Purpose};
use super::engine::{environment, failed, open, Threads};
use super::figure::{areas, FloatArea, Region, RegionKind};
use super::model::{
    Fetchable, Folders, FORMULA_PICTURE, FORMULA_PLACES, FORMULA_TEXT, FORMULA_TOKENS,
};
use super::resize::{resize, CATMULL_ROM, TRIANGLE};
use super::service::Asked as AskedService;
use super::speed::{First, Run, Sample};
use crate::apis::Task;
use super::{around, png_of, written, Machine, ModelKind, Presence};
use crate::error::{io_at, CoreError};
use crate::facade::Core;
use crate::geometry::Bounds;
use crate::pdf::text::Letter;
use image::imageops::crop_imm;
use image::{GrayImage, ImageBuffer, Luma};
use imageproc::distance_transform::Norm;
use imageproc::map::map_colors;
use imageproc::morphology::dilate;
use imageproc::region_labelling::{connected_components, Connectivity};
use ort::session::{RunOptions, Session};
use ort::value::{DynValue, Tensor};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// The side of the picture of a page that formulas are looked for in.
const PAGE_SIDE: u32 = 800;
/// How sure the model has to be of a place, the value it was published with.
const IS_PLACE: f32 = 0.5;
/// Classes of the model.
const DISPLAYED: f32 = 5.0;
const INLINE: f32 = 15.0;
const CHART: f32 = 3.0;
const CAPTION: f32 = 7.0;
const IMAGE: f32 = 14.0;
const TABLE: f32 = 21.0;
const TEXT: f32 = 22.0;
/// How far a letter may stand out of the area of its formula, in points.
const MARGIN: f64 = 3.0;

/// Lighter shades are paper.
pub(super) const PRINT_BELOW: u8 = 200;
/// The model was trained with pictures of about so many pixels, of at least and at most so many
/// rows and columns, and made at most three times as large. Their sides are multiples of the last.
const PIXELS: f64 = 80_000.0;
const LEAST_ROWS: f64 = 32.0;
const MOST_COLUMNS: f64 = 1600.0;
const LARGEST: f64 = 3.0;
/// With fewer pixels a point the model loses signs, and whole rows of the largest formulas. Every
/// row is read alone then, though that takes longer.
const LEAST_SCALE: f64 = 2.0;
/// TeX sets the scripts of a formula in at most three quarters of the size of its letters.
const IS_SCRIPT: f64 = 0.78;
/// How thick the line of a fraction is at most, in points.
const RULE: f64 = 1.0;
const STRIDE: u32 = 16;
const RELATIONS: [&str; 23] = [
    "=", "<", ">", "\\le", "\\leq", "\\leqslant", "\\ge", "\\geq", "\\geqslant", "\\approx",
    "\\equiv", "\\simeq", "\\sim", "\\cong", "\\propto", "\\triangleq", "\\coloneqq", "\\coloneq",
    "\\doteq", "\\ll", "\\gg", "\\lesssim", "\\gtrsim",
];
/// Print is looked for in blocks of this side, by their mean shade and by that of each pixel.
const BLOCK: u32 = 4;
const DARKER_BLOCK: u32 = 16;
const DARKER_PIXEL: u8 = 48;
const BEGIN: usize = 1;
const END: usize = 2;
/// The model knows no place of a token after these.
const PLACES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Formula {
    pub bounds: Bounds,
    /// Whether it stands on a line of its own.
    pub is_display: bool,
    /// `None` until it is read.
    pub latex: Option<String>,
}

/// A page that was searched for formulas.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageFormulas {
    pub page: i32,
    pub formulas: Vec<Formula>,
}

/// The picture of the page that was used last, as its formulas are read one after the other.
struct Shown {
    file: String,
    page: i32,
    picture: Arc<GrayImage>,
    scale: f64,
}

pub(super) struct Loaded {
    reader: Reader,
    /// The id of the model of the user's choice that reads, empty for that of the app, `None` when
    /// a service does.
    by: Option<String>,
    shown: Option<Shown>,
}

/// The models while they are in memory. Those who wait are served in the order they came.
pub(super) type Kept = Arc<tokio::sync::Mutex<Option<Loaded>>>;

/// Work in the background, which ends early when the user waits for the models.
pub(super) struct Work {
    run: RunOptions,
    is_stopped: AtomicBool,
}

/// The work in the background that waits or runs.
pub(super) type InBackground = Mutex<Option<Arc<Work>>>;

/// Who the models work for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Asked {
    ByUser,
    ByBackground,
}

pub struct Formulas<'a> {
    core: &'a Core,
}

impl Core {
    pub fn formulas(&self) -> Formulas<'_> {
        Formulas { core: self }
    }
}

impl Machine {
    /// It begins anew when it is its turn again.
    pub(super) fn stop_formulas_in_background(&self) {
        let work = self.in_background.lock();
        if let Some(work) = work.unwrap_or_else(PoisonError::into_inner).take() {
            work.is_stopped.store(true, Ordering::SeqCst);
            // Work that has not begun has nothing to end, and sees that it is stopped.
            let _ = work.run.terminate();
        }
    }
}

impl Formulas<'_> {
    pub fn presence(&self) -> Presence {
        self.core.ocr_machine().presence(Fetchable::Formulas)
    }

    /// Of the part that finds formulas, figures and tables, which is all that is needed here when
    /// a service reads the formulas.
    pub fn presence_of_places(&self) -> Presence {
        self.core.ocr_machine().presence(Fetchable::Places)
    }

    /// Whether all is on this machine that [`Self::on_page`] needs.
    pub(crate) async fn can_look(&self) -> bool {
        self.core.ocr_machine().folders.has(self.needed().await)
    }

    async fn needed(&self) -> Fetchable {
        // Without a library nothing was chosen.
        match self.core.apis().used(Task::Formulas).await {
            Ok(Some(_)) => Fetchable::Places,
            _ => Fetchable::Formulas,
        }
    }

    /// The id of who would read formulas now, empty for the models on this machine. `None` when
    /// nobody can.
    pub(crate) async fn reader(&self) -> Option<String> {
        match self.core.asked(Task::Formulas).await {
            Ok(Some(service)) => Some(service.name),
            Ok(None) if self.can_look().await => Some(String::new()),
            _ => None,
        }
    }

    /// Forgets the LaTeX of a held paper, so that who is chosen now reads all of it anew.
    pub async fn read_again(&self, paper_key: &str) -> Result<(), CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        let mut tx = self.core.library()?.store.begin().await?;
        let kept: Vec<(i32, String)> =
            sqlx::query_as("SELECT page, found FROM formulas WHERE file = ?")
                .bind(&file)
                .fetch_all(&mut *tx)
                .await?;
        for (page, found) in kept {
            let mut formulas: Vec<Formula> = serde_json::from_str(&found)?;
            for formula in &mut formulas {
                formula.latex = None;
            }
            sqlx::query("UPDATE formulas SET found = ? WHERE file = ? AND page = ?")
                .bind(serde_json::to_string(&formulas)?)
                .bind(&file)
                .bind(page)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        self.core.background_queue().again(paper_key);
        Ok(())
    }

    /// Brings the models onto this machine and returns when they are here, or when
    /// [`Self::stop_fetching`] ended it.
    pub async fn fetch(&self) -> Result<(), CoreError> {
        self.core.ocr_machine().fetch(Fetchable::Formulas).await?;
        let tried = self.try_choice().await;
        self.core.background_queue().wake();
        tried
    }

    /// Goes back to the model the app was made with when the one of the user's choice does not work.
    async fn try_choice(&self) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        let chosen = machine.folders.chosen(Fetchable::Formulas)?;
        let Some(chosen) = chosen.filter(|_| machine.folders.has(Fetchable::Formulas)) else {
            return Ok(());
        };
        let folders = machine.folders.clone();
        let (mut loaded, room) = machine.take(Fetchable::Formulas, &machine.formulas).await;
        let tried = behind::run(move || {
            *loaded = None;
            let try_it = || {
                environment(&folders)?;
                own_writer(&folders, &chosen)?.is_working(&RunOptions::new().map_err(failed)?)
            };
            (try_it(), room)
        });
        let (tried, room) = tried.await?;
        machine.after_use(ModelKind::Formulas, room);
        if tried.is_err() {
            self.core.model_choices().unchoose(Purpose::Formulas).await?;
        }
        tried.map_err(|e| CoreError::UnusableModel(e.to_string()))
    }

    pub(super) async fn unload(&self) {
        let machine = self.core.ocr_machine();
        machine.stop_formulas_in_background();
        *machine.formulas.lock().await = None;
    }

    /// Like [`Self::fetch`], of the part that [`Self::presence_of_places`] tells of.
    pub async fn fetch_places(&self) -> Result<(), CoreError> {
        self.core.ocr_machine().fetch(Fetchable::Places).await?;
        self.core.background_queue().wake();
        Ok(())
    }

    pub fn stop_fetching(&self) {
        self.core.ocr_machine().stop_fetching(Fetchable::Formulas);
        self.core.ocr_machine().stop_fetching(Fetchable::Places);
    }

    /// Takes the models off this machine. What they have read stays.
    pub async fn remove(&self) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        let mut loaded = machine.formulas.lock().await;
        *loaded = None;
        machine.folders.remove(Fetchable::Formulas)
    }

    /// The pages of a held paper that were searched, with their formulas.
    pub async fn pages(&self, paper_key: &str) -> Result<Vec<PageFormulas>, CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        let kept: Vec<(i32, String)> =
            sqlx::query_as("SELECT page, found FROM formulas WHERE file = ? ORDER BY page")
                .bind(&file)
                .fetch_all(self.core.library()?.store.pool())
                .await?;
        let page = |(page, found): (i32, String)| {
            let formulas = formulas_in(&found)?;
            Ok(PageFormulas { page, formulas })
        };
        kept.into_iter().map(page).collect()
    }

    /// The formulas of a page of a held paper. The first time they are looked for.
    pub async fn on_page(&self, paper_key: &str, page: i32) -> Result<Vec<Formula>, CoreError> {
        self.search(paper_key, page, Asked::ByUser).await
    }

    /// Like [`Self::on_page`], and gives way to the user.
    pub(crate) async fn on_page_in_background(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<Vec<Formula>, CoreError> {
        self.search(paper_key, page, Asked::ByBackground).await
    }

    async fn search(
        &self,
        paper_key: &str,
        page: i32,
        asked: Asked,
    ) -> Result<Vec<Formula>, CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        if let Some(kept) = self.kept(&file, page).await? {
            return Ok(kept);
        }
        let (formulas, regions) = self.look(paper_key, &file, page, asked).await?;
        sqlx::query(
            "INSERT OR IGNORE INTO formulas (file, page, found, regions) VALUES (?, ?, ?, ?)",
        )
        .bind(&file)
        .bind(page)
        .bind(serde_json::to_string(&formulas)?)
        .bind(serde_json::to_string(&regions)?)
        .execute(self.core.library()?.store.pool())
        .await?;
        Ok(self.kept(&file, page).await?.unwrap_or(formulas))
    }

    async fn look(
        &self,
        paper_key: &str,
        file: &str,
        page: i32,
        asked: Asked,
    ) -> Result<(Vec<Formula>, Vec<Region>), CoreError> {
        let find = |reader: &mut Reader, picture: &GrayImage, scale, run: &RunOptions| {
            reader.find(picture, scale, run)
        };
        self.with_page(paper_key, file, page, asked, find).await
    }

    /// Like [`Self::floats`], and searches a page again that was searched before. Its formulas stay,
    /// since reading them takes far longer. Fails with `InvalidInput` when the models are not on
    /// this machine.
    pub async fn floats_again(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<Vec<FloatArea>, CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        if self.kept(&file, page).await?.is_some() {
            let (_, regions) = self.look(paper_key, &file, page, Asked::ByUser).await?;
            sqlx::query("UPDATE formulas SET regions = ? WHERE file = ? AND page = ?")
                .bind(serde_json::to_string(&regions)?)
                .bind(&file)
                .bind(page)
                .execute(self.core.library()?.store.pool())
                .await?;
        } else {
            self.on_page(paper_key, page).await?;
        }
        self.floats(paper_key, page).await
    }

    /// The figures and tables of a page of a held paper. A page that was not searched yet is
    /// searched when the models are on this machine. Without them it has none.
    pub async fn floats(&self, paper_key: &str, page: i32) -> Result<Vec<FloatArea>, CoreError> {
        if self.can_look().await {
            self.on_page(paper_key, page).await?;
        }
        let file = self.core.find().file_of(paper_key).await?;
        let kept: Option<String> =
            sqlx::query_scalar("SELECT regions FROM formulas WHERE file = ? AND page = ?")
                .bind(&file)
                .bind(page)
                .fetch_optional(self.core.library()?.store.pool())
                .await?;
        let Some(kept) = kept else {
            return Ok(Vec::new());
        };
        let regions: Vec<Region> = serde_json::from_str(&kept)?;
        let lines = self.core.pdf().text_lines(paper_key, page).await?;
        Ok(areas(&regions, &lines))
    }

    fn in_background(&self) -> MutexGuard<'_, Option<Arc<Work>>> {
        let work = self.core.ocr_machine().in_background.lock();
        work.unwrap_or_else(PoisonError::into_inner)
    }

    /// The LaTeX of what an area of a page shows. When the area is that of a formula that was
    /// found, it is kept with it and read once only.
    pub async fn read(
        &self,
        paper_key: &str,
        page: i32,
        area: Bounds,
    ) -> Result<String, CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        let found = self.kept(&file, page).await?.unwrap_or_default();
        let kept = found.into_iter().find(|formula| formula.bounds == area);
        if let Some(latex) = kept.and_then(|formula| formula.latex) {
            return Ok(latex);
        }
        let read = self
            .read_areas(paper_key, &file, page, vec![area], Asked::ByUser, &|| {})
            .await?;
        Ok(paired(&read.into_iter().next().unwrap_or_default()))
    }

    /// Reads the formulas of a page that were not read yet, and gives way to the user. Tells when
    /// one more is kept.
    pub(crate) async fn read_page_in_background(
        &self,
        paper_key: &str,
        page: i32,
        tell: &impl Fn(),
    ) -> Result<(), CoreError> {
        let on_page = self.search(paper_key, page, Asked::ByBackground).await?;
        let file = self.core.find().file_of(paper_key).await?;
        let unread = on_page.into_iter().filter(|formula| formula.latex.is_none());
        let areas = unread.map(|formula| formula.bounds).collect();
        self.read_areas(paper_key, &file, page, areas, Asked::ByBackground, tell)
            .await?;
        Ok(())
    }

    /// The LaTeX of the areas, in no order. That of a formula that was found is kept as soon as it
    /// is read.
    async fn read_areas(
        &self,
        paper_key: &str,
        file: &str,
        page: i32,
        areas: Vec<Bounds>,
        asked: Asked,
        tell: &impl Fn(),
    ) -> Result<Vec<String>, CoreError> {
        if let Some(service) = self.core.asked(Task::Formulas).await? {
            return self
                .read_by(&service, paper_key, file, page, areas)
                .await;
        }
        let is_small = |area: &Bounds| (PIXELS / (area.w * area.h)).sqrt() < LEAST_SCALE;
        let letters = match areas.iter().any(is_small) {
            true => self.core.pdf().letters(paper_key, page).await?,
            false => Vec::new(),
        };
        let letters = Arc::new(letters);
        // Work that was stopped begins anew, but not with what it has told.
        let left = Arc::new(Mutex::new(areas));
        let (sender, mut told) = tokio::sync::mpsc::unbounded_channel();
        let read = move |reader: &mut Reader, picture: &GrayImage, scale, run: &RunOptions| {
            let areas = left.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let mut formulas = Vec::new();
            for area in &areas {
                let print = own_print(picture, *area, scale)?;
                // One of the user's choice was trained with pictures of whole formulas.
                let rows = match is_small(area) && !reader.is_own() {
                    true => rows(&print, &letters, scale),
                    false => Vec::new(),
                };
                let row = |row: Range<u32>| {
                    let height = row.end - row.start;
                    crop_imm(&print.picture, 0, row.start, print.picture.width(), height).to_image()
                };
                formulas.push(match rows.len() {
                    0 | 1 => vec![print.picture],
                    _ => rows.into_iter().map(row).collect(),
                });
            }
            let began = Instant::now();
            reader.read(&formulas, asked, run, &First::default(), |at, latex| {
                let mut left = left.lock().unwrap_or_else(PoisonError::into_inner);
                left.retain(|area| *area != areas[at]);
                // Nobody listens any more when the other side has failed.
                let _ = sender.send((areas[at], latex));
            })?;
            let time = began.elapsed();
            Ok(time.checked_div(areas.len() as u32).map(|each| (each, time)))
        };
        let keeping = async {
            let mut all = Vec::new();
            while let Some((area, latex)) = told.recv().await {
                self.keep(file, page, area, &latex).await?;
                tell();
                all.push(latex);
            }
            Ok(all)
        };
        let reading = self.with_page(paper_key, file, page, asked, read);
        let (each, all) = tokio::try_join!(reading, keeping)?;
        if let Some((each, time)) = each {
            let machine = self.core.ocr_machine();
            let timed = machine.timed_here(Fetchable::Formulas)?;
            machine.took(timed, each, all.join("\n"), time);
        }
        Ok(all)
    }

    /// Like [`Self::read_areas`], by a service, which gets all of them in one request.
    async fn read_by(
        &self,
        service: &AskedService,
        paper_key: &str,
        file: &str,
        page: i32,
        areas: Vec<Bounds>,
    ) -> Result<Vec<String>, CoreError> {
        if areas.is_empty() {
            return Ok(Vec::new());
        }
        let (picture, scale) = self.core.pdf().shades(paper_key, page).await?;
        let prints = areas.clone();
        let pictures = behind::run(move || {
            let png = |area: &Bounds| {
                png_of(&own_print(&picture, *area, scale)?.picture)
            };
            prints.iter().map(png).collect::<Result<Vec<_>, CoreError>>()
        });
        let pictures = pictures.await??;
        let began = Instant::now();
        let read = service.read_formulas(&pictures).await?;
        let timed = Timed::of_service(Task::Formulas, service);
        let time = began.elapsed();
        let each = time / pictures.len() as u32;
        let latex: Vec<&str> = read.iter().flatten().map(String::as_str).collect();
        let machine = self.core.ocr_machine();
        machine.took(timed, each, latex.join("\n"), time);
        let mut all = Vec::new();
        for (area, latex) in areas.into_iter().zip(read) {
            if let Some(latex) = latex {
                self.keep(file, page, area, &latex).await?;
                all.push(latex);
            }
        }
        Ok(all)
    }

    async fn kept(&self, file: &str, page: i32) -> Result<Option<Vec<Formula>>, CoreError> {
        let kept: Option<String> =
            sqlx::query_scalar("SELECT found FROM formulas WHERE file = ? AND page = ?")
                .bind(file)
                .bind(page)
                .fetch_optional(self.core.library()?.store.pool())
                .await?;
        kept.map(|kept| formulas_in(&kept)).transpose()
    }

    /// Does nothing for an area that is not that of a formula that was found.
    async fn keep(
        &self,
        file: &str,
        page: i32,
        area: Bounds,
        latex: &str,
    ) -> Result<(), CoreError> {
        let mut tx = self.core.library()?.store.begin().await?;
        let kept: Option<String> =
            sqlx::query_scalar("SELECT found FROM formulas WHERE file = ? AND page = ?")
                .bind(file)
                .bind(page)
                .fetch_optional(&mut *tx)
                .await?;
        let Some(kept) = kept else {
            return Ok(());
        };
        let mut formulas: Vec<Formula> = serde_json::from_str(&kept)?;
        for formula in formulas.iter_mut().filter(|f| f.bounds == area) {
            formula.latex = Some(latex.to_owned());
        }
        sqlx::query("UPDATE formulas SET found = ? WHERE file = ? AND page = ?")
            .bind(serde_json::to_string(&formulas)?)
            .bind(file)
            .bind(page)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Fails with `InvalidInput` when the models are not on this machine. What the user asks for
    /// ends the work in the background, which then begins anew behind it.
    async fn with_page<T: Send + 'static>(
        &self,
        paper_key: &str,
        file: &str,
        page: i32,
        asked: Asked,
        task: impl Fn(&mut Reader, &GrayImage, f64, &RunOptions) -> Result<T, CoreError>
            + Clone
            + Send
            + 'static,
    ) -> Result<T, CoreError> {
        let machine = self.core.ocr_machine();
        let needed = self.needed().await;
        machine.require(needed)?;
        // Before the options of a run, which are made by the library that this loads.
        environment(&machine.folders)?;
        loop {
            let work = Arc::new(Work {
                run: RunOptions::new().map_err(failed)?,
                is_stopped: AtomicBool::new(false),
            });
            let before = match asked {
                Asked::ByUser => self.in_background().take(),
                Asked::ByBackground => self.in_background().replace(work.clone()),
            };
            if let (Asked::ByUser, Some(before)) = (asked, before) {
                before.is_stopped.store(true, Ordering::SeqCst);
                before.run.terminate().map_err(failed)?;
            }
            let (own, task) = (work.clone(), task.clone());
            let done = self
                .with_models(needed, paper_key, file, page, move |reader, picture, scale| {
                    task(reader, picture, scale, &own.run)
                })
                .await;
            if done.is_ok() || !work.is_stopped.load(Ordering::SeqCst) {
                return done;
            }
        }
    }

    async fn with_models<T: Send + 'static>(
        &self,
        needed: Fetchable,
        paper_key: &str,
        file: &str,
        page: i32,
        work: impl FnOnce(&mut Reader, &GrayImage, f64) -> Result<T, CoreError> + Send + 'static,
    ) -> Result<T, CoreError> {
        let machine = self.core.ocr_machine();
        let (mut loaded, room) = machine.take(needed, &machine.formulas).await;
        let shown = loaded.as_mut().and_then(|loaded| loaded.shown.take());
        let shown = match shown.filter(|shown| shown.file == file && shown.page == page) {
            Some(shown) => shown,
            None => {
                let (picture, scale) = self.core.pdf().shades(paper_key, page).await?;
                Shown {
                    file: file.to_owned(),
                    page,
                    picture: Arc::new(picture),
                    scale,
                }
            }
        };
        let folders = machine.folders.clone();
        let chosen = folders.chosen(needed)?;
        let id = chosen.as_ref().map(Chosen::id).unwrap_or_default();
        let by = (needed == Fetchable::Formulas).then_some(id);
        let done = behind::run(move || {
            let work = || {
                // Somebody else may have been chosen to read since.
                if loaded.as_ref().is_some_and(|loaded| loaded.by != by) {
                    *loaded = None;
                }
                let loaded = match &mut *loaded {
                    Some(loaded) => loaded,
                    empty => empty.insert(Loaded {
                        reader: Reader::open(&folders, needed, chosen.as_ref())?,
                        by,
                        shown: None,
                    }),
                };
                let done = work(&mut loaded.reader, &shown.picture, shown.scale);
                loaded.shown = Some(shown);
                done
            };
            (work(), room)
        });
        let (done, room) = done.await?;
        machine.after_use(ModelKind::Formulas, room);
        done
    }
}

/// An area with black print on white paper, without the print whose middle lies outside: the lines
/// are so close that the area of a formula has parts of the letters around it, which would be read
/// as hats and bars.
fn own_print(picture: &GrayImage, area: Bounds, scale: f64) -> Result<Print, CoreError> {
    let side = |from: f64, length: f64, all: u32| {
        let start = ((from - MARGIN) * scale).clamp(0.0, all as f64) as u32;
        let end = ((from + length + MARGIN) * scale).clamp(0.0, all as f64) as u32;
        (start, end.saturating_sub(start))
    };
    let (left, w) = side(area.x, area.w, picture.width());
    let (top, h) = side(area.y, area.h, picture.height());
    if !area.is_finite() || w == 0 || h == 0 {
        return Err(CoreError::InvalidInput(
            "the area lies outside its page".to_owned(),
        ));
    }
    let mut print = on_white(&crop_imm(picture, left, top, w, h).to_image());
    let mask = map_colors(&print, |shade| {
        Luma([if shade[0] < PRINT_BELOW { 255 } else { 0 }])
    });
    let parts = connected_components(&mask, Connectivity::Eight, Luma([0]));
    let boxes = boxes(&parts);
    let middle = |from: u32, to: u32, start: u32| (start as f64 + (from + to) as f64 / 2.0) / scale;
    let is_own = |part: &u32| {
        boxes.get(part).is_some_and(|&[x0, y0, x1, y1]| {
            // The line of a table that the formula stands in.
            if x0 == 0 && x1 + 1 == w {
                return false;
            }
            let (x, y) = (middle(x0, x1, left), middle(y0, y1, top));
            (area.x..=area.x + area.w).contains(&x) && (area.y..=area.y + area.h).contains(&y)
        })
    };
    let own = map_colors(&parts, |part| {
        Luma([if is_own(&part[0]) { 255 } else { 0 }])
    });
    // The soft edge of the letters.
    let own = dilate(&own, Norm::LInf, 2);
    for (shade, own) in print.pixels_mut().zip(own.pixels()) {
        if own[0] == 0 {
            shade[0] = 255;
        }
    }
    Ok(Print {
        picture: print,
        left,
        top,
    })
}

/// The rows of a formula from top to bottom. A row ends where the paper is blank from side to side,
/// but the halves of a fraction and what has no letter of full size, such as the limits of a sum,
/// belong to the row they stand at. All of it is one row when the PDF tells of no letters.
fn rows(print: &Print, letters: &[Letter], scale: f64) -> Vec<Range<u32>> {
    let picture = &print.picture;
    let (width, height) = picture.dimensions();
    let has_ink = |x: u32, y: u32| picture.get_pixel(x, y)[0] < PRINT_BELOW;
    let mut rows: Vec<Range<u32>> = Vec::new();
    for y in (0..height).filter(|y| (0..width).any(|x| has_ink(x, *y))) {
        match rows.last_mut() {
            Some(row) if row.end == y => row.end += 1,
            _ => rows.push(y..y + 1),
        }
    }
    let place = |letter: &Letter| {
        let (x, y) = (letter.x * scale - print.left as f64, letter.y * scale - print.top as f64);
        let is_inside = x >= 0.0 && y >= 0.0 && x < width as f64 && y < height as f64;
        is_inside.then_some((x as u32, y as u32, letter.size))
    };
    let mut letters: Vec<(u32, u32, f64)> = letters.iter().filter_map(place).collect();
    let largest = letters.iter().map(|letter| letter.2).fold(0.0, f64::max);
    letters.retain(|letter| letter.2 > IS_SCRIPT * largest);
    if letters.is_empty() {
        return Vec::new();
    }
    let columns = |row: &Range<u32>| -> Vec<u32> {
        let own = letters.iter().filter(|letter| row.contains(&letter.1));
        own.map(|letter| letter.0).collect()
    };

    let mask = map_colors(picture, |shade| {
        Luma([if shade[0] < PRINT_BELOW { 255 } else { 0 }])
    });
    let parts = connected_components(&mask, Connectivity::Eight, Luma([0]));
    let boxes = boxes(&parts);
    let is_rule = |x: u32, y: u32| {
        boxes.get(&parts.get_pixel(x, y)[0]).is_some_and(|&[x0, y0, x1, y1]| {
            let (w, h) = (x1 + 1 - x0, y1 + 1 - y0);
            h as f64 <= RULE * scale && w > 3 * h
        })
    };
    // Where the lines of fractions are that all letters of a row look at.
    let faced = |row: &Range<u32>, is_down: bool| -> Option<Vec<u32>> {
        let next = |x: u32| match is_down {
            true => (row.end..height).find(|y| has_ink(x, *y)),
            false => (0..row.start).rev().find(|y| has_ink(x, *y)),
        };
        let rule = |x: u32| next(x).filter(|y| is_rule(x, *y));
        columns(row).into_iter().map(rule).collect()
    };
    let mut at = 0;
    while at < rows.len() {
        let (up, down) = (faced(&rows[at], false), faced(&rows[at], true));
        let seen = up.into_iter().chain(down).flatten();
        let with = seen.filter_map(|y| rows.iter().position(|row| row.contains(&y)));
        let (first, last) = with.fold((at, at), |(a, b), row| (a.min(row), b.max(row)));
        if first == last {
            at += 1;
            continue;
        }
        let whole = rows[first].start..rows[last].end;
        rows.splice(first..=last, [whole]);
        at = 0;
    }
    while let Some(at) = rows.iter().position(|row| columns(row).is_empty()) {
        let above = at.checked_sub(1).map(|above| rows[at].start - rows[above].end);
        let below = rows.get(at + 1).map(|below| below.start - rows[at].end);
        let first = match (above, below) {
            (Some(above), Some(below)) if above > below => at,
            (Some(_), _) => at - 1,
            (None, Some(_)) => at,
            (None, None) => break,
        };
        let whole = rows[first].start..rows[first + 1].end;
        rows.splice(first..=first + 1, [whole]);
    }
    rows
}

/// The rows as one formula, with their relations below each other when a row begins with one, and
/// their beginnings otherwise.
fn aligned(rows: &[String]) -> String {
    let is_led = rows.iter().any(|row| relation(row) == Some(0));
    let align = |row: &String| {
        let at = relation(row).filter(|_| is_led).unwrap_or(0);
        let is_going_on = row.starts_with(['+', '-']) && !rows[0].eq(row);
        let (before, after) = row.split_at(if is_going_on { 0 } else { at });
        format!("{before}&{after}")
    };
    let rows: Vec<String> = rows.iter().map(align).collect();
    format!("\\begin{{aligned}}{}\\end{{aligned}}", rows.join("\\\\"))
}

/// Where the first relation of a row stands that is in no group.
fn relation(row: &str) -> Option<usize> {
    let (mut depth, mut at) = (0, 0);
    while let Some(first) = row[at..].chars().next() {
        let rest = &row[at + first.len_utf8()..];
        let name = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        let length = match first {
            '\\' if name > 0 => 1 + name,
            '\\' => 1 + rest.chars().next().map_or(0, char::len_utf8),
            _ => first.len_utf8(),
        };
        let token = &row[at..at + length];
        match token {
            "{" | "\\left" | "\\begin" => depth += 1,
            "}" | "\\right" | "\\end" => depth -= 1,
            _ if depth == 0 && RELATIONS.contains(&token) => return Some(at),
            _ => {}
        }
        at += length;
    }
    None
}

/// The box around each part of a picture, by its number.
fn boxes(parts: &ImageBuffer<Luma<u32>, Vec<u32>>) -> HashMap<u32, [u32; 4]> {
    let mut boxes: HashMap<u32, [u32; 4]> = HashMap::new();
    for (x, y, part) in parts.enumerate_pixels().filter(|(.., part)| part[0] > 0) {
        let [x0, y0, x1, y1] = boxes.entry(part[0]).or_insert([x, y, x, y]);
        (*x0, *y0) = (x.min(*x0), y.min(*y0));
        (*x1, *y1) = (x.max(*x1), y.max(*y1));
    }
    boxes
}

/// The usual shade is that of the paper. A scan has it gray and with specks, a PDF white already.
fn on_white(picture: &GrayImage) -> GrayImage {
    let mut shades = picture.as_raw().clone();
    let half = shades.len() / 2;
    let paper = *shades.select_nth_unstable(half).1 as f32;
    let darkest = shades.iter().copied().min().unwrap_or(0) as f32;
    let range = (paper - darkest).max(1.0);
    map_colors(picture, |shade| {
        let darker = (paper - shade[0] as f32) / range;
        Luma([(255.0 * (1.0 - darker)).clamp(0.0, 255.0) as u8])
    })
}

/// What a formula shows, and where that lies in the picture of its page.
struct Print {
    picture: GrayImage,
    left: u32,
    top: u32,
}

struct Reader {
    places: Session,
    /// `None` when a service reads.
    writer: Option<Writer>,
}

enum Writer {
    OfApp(AppWriter),
    Own(Box<written::Writer>),
}

struct AppWriter {
    picture: Session,
    /// Two, as each writes one formula at a time.
    text: [Session; 2],
    tokens: Vec<String>,
}

/// How fast the model is that is chosen in `folders`.
pub(super) fn sample(
    folders: &Folders,
    pictures: Vec<GrayImage>,
    run: &Run,
) -> Result<Sample, CoreError> {
    let chosen = folders.chosen(Fetchable::Formulas)?;
    let mut reader = Reader::open(folders, Fetchable::Formulas, chosen.as_ref())?;
    let formulas: Vec<Vec<GrayImage>> = pictures.into_iter().map(|one| vec![one]).collect();
    let (asked, options) = (Asked::ByUser, &run.options);
    reader.read(&formulas[..1], asked, options, &First::default(), |_, _| {})?;
    let first = First::default();
    let latex = Mutex::new(Vec::new());
    let began = Instant::now();
    reader.read(&formulas, asked, options, &first, |_, one| {
        latex.lock().unwrap_or_else(PoisonError::into_inner).push(one)
    })?;
    let time = began.elapsed();
    let latex = latex.into_inner().unwrap_or_else(PoisonError::into_inner);
    Ok(Sample {
        text: latex.join("\n"),
        ttft: first.after(began),
        time,
    })
}

/// The model of the user's choice.
fn own_writer(folders: &Folders, chosen: &Chosen) -> Result<written::Writer, CoreError> {
    let How::Formulas { writer, manner } = &chosen.how else {
        return Err(failed(format!("{} reads no formulas", chosen.id())));
    };
    let files = folders.files_of(Fetchable::Formulas, chosen);
    let text = files.iter().find(|file| file.ends_with(writer));
    match (files.first(), text, files.last()) {
        (Some(picture), Some(text), Some(tokens)) => {
            written::Writer::open(folders, [picture, text, tokens], manner.clone())
        }
        _ => Err(failed(format!("{} lacks a file", chosen.id()))),
    }
}

impl Reader {
    fn is_own(&self) -> bool {
        matches!(self.writer, Some(Writer::Own(_)))
    }

    fn open(
        folders: &Folders,
        needed: Fetchable,
        chosen: Option<&Chosen>,
    ) -> Result<Reader, CoreError> {
        let environment = environment(folders)?;
        let open = |file, threads| open(environment, &folders.find(file)?, None, threads);
        // The steps of the writing are so small that more threads take longer for them.
        let text = || open(&FORMULA_TEXT, Threads::Some(1));
        let writer = || match chosen {
            Some(chosen) => Ok(Writer::Own(Box::new(own_writer(folders, chosen)?))),
            None => Ok::<_, CoreError>(Writer::OfApp(AppWriter {
                picture: open(&FORMULA_PICTURE, Threads::Behind)?,
                text: [text()?, text()?],
                tokens: tokens(&folders.find(&FORMULA_TOKENS)?)?,
            })),
        };
        Ok(Reader {
            places: open(&FORMULA_PLACES, Threads::Behind)?,
            writer: (needed == Fetchable::Formulas).then(writer).transpose()?,
        })
    }

    fn find(
        &mut self,
        picture: &GrayImage,
        scale: f64,
        run: &RunOptions,
    ) -> Result<(Vec<Formula>, Vec<Region>), CoreError> {
        let small = resize(picture, PAGE_SIDE, PAGE_SIDE, &CATMULL_ROM);
        let plane: Vec<f32> = small.pixels().map(|p| p[0] as f32 / 255.0).collect();
        let side = PAGE_SIDE as usize;
        let shape = |length: u32| PAGE_SIDE as f32 / length as f32;
        let factors = vec![shape(picture.height()), shape(picture.width())];
        let inputs = ort::inputs![
            "im_shape" => Tensor::from_array(([1, 2], vec![PAGE_SIDE as f32; 2])).map_err(failed)?,
            "image" => Tensor::from_array(([1, 3, side, side], plane.repeat(3))).map_err(failed)?,
            "scale_factor" => Tensor::from_array(([1, 2], factors)).map_err(failed)?,
        ];
        let output = self.places.run_with_options(inputs, run).map_err(failed)?;
        let (shape, places) = output[0].try_extract_tensor::<f32>().map_err(failed)?;
        // The class, how sure the model is, and four corners.
        let places = places
            .chunks_exact(shape[1] as usize)
            .filter(|place| place[1] > IS_PLACE);
        let (mut formulas, mut regions) = (Vec::new(), Vec::new());
        for place in places {
            let corner = |at: usize| (place[2 + 2 * at], place[3 + 2 * at]);
            let Bounds { x, y, w, h } = around(&[corner(0), corner(1), corner(2), corner(3)]);
            let bounds = Bounds {
                x: x / scale,
                y: y / scale,
                w: w / scale,
                h: h / scale,
            };
            let mut region = |kind| regions.push(Region { kind, bounds });
            match place[0] {
                CHART | IMAGE => region(RegionKind::Picture),
                TABLE => region(RegionKind::Table),
                CAPTION => region(RegionKind::Caption),
                TEXT => region(RegionKind::Text),
                DISPLAYED | INLINE => formulas.push(Formula {
                    bounds,
                    is_display: place[0] == DISPLAYED,
                    latex: None,
                }),
                _ => {}
            }
        }
        Ok((formulas, regions))
    }

    /// The rows of each formula are read alone and put together. Tells each formula when it is
    /// read.
    fn read(
        &mut self,
        formulas: &[Vec<GrayImage>],
        asked: Asked,
        run: &RunOptions,
        first: &First,
        tell: impl Fn(usize, String) + Sync,
    ) -> Result<(), CoreError> {
        let writer = match &mut self.writer {
            Some(Writer::OfApp(writer)) => writer,
            Some(Writer::Own(writer)) => {
                for (at, picture) in formulas.iter().flatten().enumerate() {
                    tell(at, writer.read(picture, run, first)?);
                }
                return Ok(());
            }
            None => return Err(failed("the model that reads formulas is not open")),
        };
        let rows = formulas.iter().enumerate();
        let rows = rows.flat_map(|(at, rows)| (0..rows.len()).map(move |row| (at, row)));
        let next = Mutex::new(rows);
        let read: Vec<Mutex<Vec<Option<String>>>> = formulas
            .iter()
            .map(|rows| Mutex::new(vec![None; rows.len()]))
            .collect();
        let (seer, tokens) = (Mutex::new(&mut writer.picture), &writer.tokens);
        let work = |writer: &mut Session| -> Result<(), CoreError> {
            loop {
                let row = next.lock().unwrap_or_else(PoisonError::into_inner).next();
                let Some((at, row)) = row else {
                    return Ok(());
                };
                let latex = match prepared(&formulas[at][row]) {
                    Some(picture) => {
                        let seen = {
                            let mut seer = seer.lock().unwrap_or_else(PoisonError::into_inner);
                            see(&mut seer, picture, run)?
                        };
                        joined(&write(writer, &seen, run, first)?, tokens)
                    }
                    None => String::new(),
                };
                let mut rows = read[at].lock().unwrap_or_else(PoisonError::into_inner);
                rows[row] = Some(latex);
                if let Some(mut rows) = rows.iter().cloned().collect::<Option<Vec<String>>>() {
                    match rows.len() {
                        1 => tell(at, rows.remove(0)),
                        _ => tell(at, aligned(&rows)),
                    }
                }
            }
        };
        let [one, second] = &mut writer.text;
        if formulas.iter().map(Vec::len).sum::<usize>() < 2 {
            return work(one);
        }
        std::thread::scope(|threads| {
            let other = threads.spawn(|| {
                if asked == Asked::ByBackground {
                    behind::step_back();
                }
                work(second)
            });
            let own = work(one);
            let other = other.join().map_err(|_| failed("a thread failed"))?;
            own.and(other)
        })
    }
}

fn formulas_in(kept: &str) -> Result<Vec<Formula>, CoreError> {
    let mut formulas: Vec<Formula> = serde_json::from_str(kept)?;
    for latex in formulas.iter_mut().filter_map(|one| one.latex.as_mut()) {
        *latex = paired(latex);
    }
    Ok(formulas)
}

/// Without each `\left`, `\middle` and `\right` that has no partner in its group or cell, which no
/// program draws. The sign after it stays, in its usual size.
fn paired(latex: &str) -> String {
    // Where commands begin and end.
    let mut lone: Vec<Range<usize>> = Vec::new();
    let mut groups: Vec<Vec<Range<usize>>> = vec![Vec::new()];
    let mut at = 0;
    while let Some(sign) = latex[at..].chars().next() {
        let mut end = at + sign.len_utf8();
        if sign == '\\' {
            let name = latex[end..].chars();
            let letters = name.take_while(char::is_ascii_alphabetic).count();
            end += match letters {
                0 => latex[end..].chars().next().map_or(0, char::len_utf8),
                _ => letters,
            };
        }
        let open = groups.last_mut();
        match (&latex[at..end], open) {
            ("{" | r"\begin", _) => groups.push(Vec::new()),
            ("}" | r"\end", Some(open)) => {
                lone.append(open);
                if groups.len() > 1 {
                    groups.pop();
                }
            }
            ("&" | r"\\", Some(open)) => lone.append(open),
            (r"\left", Some(open)) => open.push(at..end),
            (r"\middle", Some(open)) if open.is_empty() => lone.push(at..end),
            (r"\right", Some(open)) => {
                if open.pop().is_none() {
                    lone.push(at..end);
                }
            }
            _ => {}
        }
        at = end;
    }
    lone.extend(groups.into_iter().flatten());
    lone.sort_by_key(|one| one.start);
    let mut text = String::new();
    let mut from = 0;
    for one in lone {
        text.push_str(&latex[from..one.start]);
        // A dot after it stands for no sign.
        let after = latex[one.end..].trim_start();
        from = match after.strip_prefix('.') {
            Some(after) => latex.len() - after.len(),
            None => one.end,
        };
    }
    text + &latex[from..]
}

/// What the model keeps of a picture, by the names of its layers.
fn see(
    model: &mut Session,
    (rows, columns, input): (usize, usize, Vec<f32>),
    run: &RunOptions,
) -> Result<Vec<(String, DynValue)>, CoreError> {
    let input = Tensor::from_array(([1, 1, rows, columns], input)).map_err(failed)?;
    let input = ort::inputs!["img" => input];
    let seen = model.run_with_options(input, run).map_err(failed)?;
    let seen = seen.into_iter().map(|(name, value)| (name.to_owned(), value));
    Ok(seen.collect())
}

/// The tokens for what was seen.
fn write(
    model: &mut Session,
    seen: &[(String, DynValue)],
    run: &RunOptions,
    first: &First,
) -> Result<Vec<usize>, CoreError> {
    // What was written so far, for each layer, as the model keeps it.
    let mut written: Vec<(String, DynValue)> = Vec::new();
    for (name, value) in seen {
        let shape = value.shape();
        let empty = [1, shape[1] as usize, 0, shape[3] as usize];
        let empty = Tensor::<f32>::new(model.allocator(), empty).map_err(failed)?;
        written.push((name.replace("cross", "past"), empty.into_dyn()));
    }
    let mut text: Vec<usize> = Vec::new();
    // The last token, and two that the model expects after it. They count as far as the model
    // writes the same after reading them.
    let mut next = vec![BEGIN];
    while text.len() < PLACES - 1 {
        next.truncate(PLACES - text.len());
        let ids: Vec<i64> = next.iter().map(|token| *token as i64).collect();
        let ids = Tensor::from_array(([1, ids.len()], ids)).map_err(failed)?;
        let mut inputs = ort::inputs!["ids" => ids];
        for (name, value) in seen {
            inputs.push((name.into(), value.into()));
        }
        for (name, value) in &written {
            inputs.push((name.into(), value.into()));
        }
        let mut output = model.run_with_options(inputs, run).map_err(failed)?;
        let (after, expected) = {
            let (shape, sure) = output["logits"].try_extract_tensor().map_err(failed)?;
            let rows = sure.chunks_exact(shape[2] as usize);
            let (_, expected) = output["proposals"]
                .try_extract_tensor::<i64>()
                .map_err(failed)?;
            (
                rows.map(likeliest).collect::<Vec<usize>>(),
                expected.to_vec(),
            )
        };
        let right = next[1..].iter().zip(&after);
        let read = 1 + right
            .take_while(|(expected, token)| expected == token)
            .count();
        text.extend(&next[1..read]);
        text.push(after[read - 1]);
        first.is_here();
        if let Some(end) = text.iter().position(|token| *token == END) {
            text.truncate(end);
            break;
        }
        for (name, value) in &mut written {
            let present = name.replace("past", "present");
            let present = output.remove(&present).ok_or_else(|| failed(present))?;
            *value = without_last(present, next.len() - read)?;
        }
        let expected = expected.chunks_exact(expected.len() / next.len());
        let expected = expected.skip(read - 1).take(1).flatten();
        let last = after[read - 1];
        next = std::iter::once(last)
            .chain(expected.map(|token| *token as usize))
            .collect();
    }
    Ok(text)
}

/// The tokens as LaTeX, with a space where a command would run into a letter.
fn joined(tokens: &[usize], vocabulary: &[String]) -> String {
    let mut text: Vec<u8> = Vec::new();
    let mut is_command = false;
    for token in tokens.iter().filter_map(|token| vocabulary.get(*token)) {
        if token == "<sp>" {
            text.push(b' ');
            is_command = false;
        } else if let Some(name) = token.strip_prefix('<').and_then(|t| t.strip_suffix('>')) {
            // Bytes of letters without a token of their own. The other names are no text.
            let byte = name.strip_prefix("0x");
            text.extend(byte.and_then(|byte| u8::from_str_radix(byte, 16).ok()));
            is_command = false;
        } else {
            let is_letter = token.starts_with(|c: char| c.is_ascii_alphabetic());
            if is_command && is_letter {
                text.push(b' ');
            }
            text.extend(token.as_bytes());
            let name = token.strip_prefix('\\');
            is_command = name.is_some_and(|name| name.ends_with(|c: char| c.is_ascii_alphabetic()));
        }
    }
    String::from_utf8_lossy(&text).trim().to_owned()
}

/// The state of the model without its last steps.
fn without_last(state: DynValue, steps: usize) -> Result<DynValue, CoreError> {
    if steps == 0 {
        return Ok(state);
    }
    let (shape, values) = state.try_extract_tensor::<f32>().map_err(failed)?;
    let [heads, all, width] = [shape[1], shape[2], shape[3]].map(|side| side as usize);
    let kept = all - steps;
    let of_head = values.chunks_exact(all * width);
    let values: Vec<f32> = of_head
        .flat_map(|head| &head[..kept * width])
        .copied()
        .collect();
    let kept = Tensor::from_array(([1, heads, kept, width], values)).map_err(failed)?;
    Ok(kept.into_dyn())
}

pub(super) fn likeliest(row: &[f32]) -> usize {
    let best = |best: (usize, f32), (at, sure): (usize, &f32)| match *sure > best.1 {
        true => (at, *sure),
        false => best,
    };
    row.iter().enumerate().fold((0, f32::MIN), best).0
}

/// The print on white paper as the model wants it: rows, columns and shades. `None` when there is
/// no print.
fn prepared(picture: &GrayImage) -> Option<(usize, usize, Vec<f32>)> {
    let (width, height) = picture.dimensions();
    let has_print = |x: u32, y: u32| {
        let (w, h) = (BLOCK.min(width - x), BLOCK.min(height - y));
        let darkness = || {
            let pixels = (0..h).flat_map(move |dy| (0..w).map(move |dx| (x + dx, y + dy)));
            pixels.map(|(x, y)| 255 - picture.get_pixel(x, y)[0])
        };
        darkness().any(|dark| dark > DARKER_PIXEL)
            || darkness().map(u32::from).sum::<u32>() > DARKER_BLOCK * BLOCK * BLOCK
    };
    let starts = |side: u32| (0..side).step_by(BLOCK as usize);
    let blocks = starts(height).flat_map(|y| starts(width).map(move |x| (x, y)));
    let printed: Vec<(u32, u32)> = blocks.filter(|(x, y)| has_print(*x, *y)).collect();
    let (left, right) = (
        printed.iter().map(|b| b.0).min()?,
        printed.iter().map(|b| b.0).max()?,
    );
    let (top, bottom) = (
        printed.iter().map(|b| b.1).min()?,
        printed.iter().map(|b| b.1).max()?,
    );
    let (right, bottom) = ((right + BLOCK).min(width), (bottom + BLOCK).min(height));
    let around = (right - left).min(bottom - top) / 10 + 2;
    let (left, top) = (left.saturating_sub(around), top.saturating_sub(around));
    let (right, bottom) = ((right + around).min(width), (bottom + around).min(height));
    let (w, h) = (right - left, bottom - top);
    let print = crop_imm(picture, left, top, w, h).to_image();
    let scale = (PIXELS / (w as f64 * h as f64)).sqrt().min(LARGEST);
    let scale = scale
        .max(LEAST_ROWS / h as f64)
        .min(MOST_COLUMNS / w as f64);
    let side = |length: u32| ((length as f64 * scale).round_ties_even() as u32).max(1);
    let print = resize(&print, side(w), side(h), &TRIANGLE);
    let (columns, rows) = (
        print.width().next_multiple_of(STRIDE),
        print.height().next_multiple_of(STRIDE),
    );
    let mut paper = GrayImage::from_pixel(columns, rows, Luma([255]));
    image::imageops::replace(&mut paper, &print, 0, 0);
    let shades = paper.pixels().map(|p| p[0] as f32 / 127.5 - 1.0).collect();
    Some((rows as usize, columns as usize, shades))
}

fn tokens(path: &Path) -> Result<Vec<String>, CoreError> {
    #[derive(Deserialize)]
    struct Vocabulary {
        tokens: Vec<String>,
    }
    let file = std::fs::read(path).map_err(|e| io_at(path, e))?;
    Ok(serde_json::from_slice::<Vocabulary>(&file)?.tokens)
}
