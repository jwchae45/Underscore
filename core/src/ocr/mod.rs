//! Reads the pages of a PDF that have no letters, such as those of a scan.

mod chosen;
mod correction;
mod difference;
mod engine;
mod figure;
mod formula;
mod gpu;
mod meaning;
mod model;
mod order;
mod resources;
mod service;
mod table;
mod translation;

use crate::error::{io_at, CoreError};
use crate::facade::Core;
use crate::find::page_text;
use crate::geometry::{union_bounds, Bounds};
use crate::pdf::text::{has_letters, Direction, Glyph, TextLine};
use crate::util::now;
use difference::different_words;
use engine::{within, Corners, Engine, Letter};
use model::{Fetchable, Folders};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

pub use chosen::{LocalModel, ModelChoice, ModelChoices, Offer, Offers, Purpose};
pub use figure::FloatArea;
pub use formula::{Formula, Formulas, PageFormulas};
pub use gpu::Gpu;
pub use meaning::{Answers, Meanings, Passage};
pub use model::OcrModel;
pub(crate) use resources::in_background;
pub use resources::{
    InMemory, MemoryUse, ModelInMemory, ModelKind, Performance, ResourceState, Resources,
};
pub use service::{Service, ServiceKey, TranslationChoice};
pub use translation::{listed_words, Term, Translated, Translations};

/// A printed line as it was read, in points from the top left of its page.
#[derive(Serialize, Deserialize)]
struct ReadLine {
    corners: Corners,
    letters: Vec<Letter>,
    /// Where the correction reads other words, `None` for a line that was read without one.
    #[serde(default)]
    changes: Option<Vec<Change>>,
}

/// Words that the correction reads in another way.
#[derive(Serialize, Deserialize)]
struct Change {
    /// The letters that stand there without it, by their place in the line.
    instead_of: Range<usize>,
    letters: Vec<Letter>,
    applies: bool,
}

fn text_of(letters: &[Letter]) -> String {
    letters.iter().map(|letter| letter.0).collect()
}

impl ReadLine {
    fn new(corners: Corners, letters: Vec<Letter>, corrected: Option<Vec<Letter>>) -> ReadLine {
        let changes = corrected.map(|corrected| {
            let change = |(instead_of, by): (Range<usize>, Range<usize>)| Change {
                instead_of,
                letters: corrected[by].to_vec(),
                applies: true,
            };
            let different = different_words(&letters, &corrected).into_iter();
            different.map(change).collect()
        });
        ReadLine {
            corners,
            letters,
            changes,
        }
    }

    fn counting(&self) -> Vec<&Letter> {
        let (mut counting, mut from) = (Vec::new(), 0);
        for change in self.changes.iter().flatten().filter(|c| c.applies) {
            counting.extend(&self.letters[from..change.instead_of.start]);
            counting.extend(&change.letters);
            from = change.instead_of.end;
        }
        counting.extend(&self.letters[from..]);
        counting
    }

    /// The place of a change, from the top of the line to its bottom and in its middle only.
    fn place_of(&self, change: &Change) -> (Bounds, Bounds) {
        let both = || {
            self.letters[change.instead_of.clone()]
                .iter()
                .chain(&change.letters)
        };
        let from = both().map(|letter| letter.1).fold(f32::MAX, f32::min);
        let to = both().map(|letter| letter.2).fold(f32::MIN, f32::max);
        let at = |along, down| within(&self.corners, along, down);
        let (start, end) = (at(from, 0.5), at(to, 0.5));
        (
            around(&[at(from, 0.0), at(to, 0.0), at(to, 1.0), at(from, 1.0)]),
            around(&[start, end, end, start]),
        )
    }

    fn direction(&self) -> Direction {
        let [start, end, ..] = self.corners;
        let (across, down) = (end.0 - start.0, end.1 - start.1);
        match (across.abs() >= down.abs(), across > 0.0, down > 0.0) {
            (true, true, _) => Direction::Right,
            (true, false, _) => Direction::Left,
            (false, _, true) => Direction::Down,
            (false, _, false) => Direction::Up,
        }
    }

    fn text_line(&self) -> Option<TextLine> {
        let glyphs = self
            .counting()
            .into_iter()
            .map(|Letter(text, from, to, _)| {
                let corners = [(*from, 0.0), (*to, 0.0), (*to, 1.0), (*from, 1.0)];
                let corners = corners.map(|(along, down)| within(&self.corners, along, down));
                Glyph {
                    text: *text,
                    bounds: around(&corners),
                }
            });
        let glyphs: Vec<Glyph> = glyphs.collect();
        let boxes: Vec<Bounds> = glyphs.iter().map(|glyph| glyph.bounds).collect();
        Some(TextLine {
            bounds: union_bounds(&boxes)?,
            direction: self.direction(),
            glyphs,
        })
    }
}

fn around(corners: &Corners) -> Bounds {
    let side = |of: fn(&(f32, f32)) -> f32| {
        let values = corners.iter().map(of);
        let (from, to) = values.fold((f32::MAX, f32::MIN), |(from, to), value| {
            (from.min(value), to.max(value))
        });
        (from as f64, (to - from) as f64)
    };
    let ((x, w), (y, h)) = (side(|p| p.0), side(|p| p.1));
    Bounds { x, y, w, h }
}

/// Whether two boxes meet, also one without a height.
fn touches(a: &Bounds, b: &Bounds) -> bool {
    a.x <= b.x + b.w && b.x <= a.x + a.w && a.y <= b.y + b.h && b.y <= a.y + a.h
}

fn text_lines(lines: &[ReadLine]) -> Vec<TextLine> {
    lines.iter().filter_map(ReadLine::text_line).collect()
}

/// What this machine reads with. It is not kept in the library, which another machine may use too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OcrChoice {
    /// What pages are read with that nothing has read yet.
    pub model: OcrModel,
    /// `None` for the processor. Then no GPU is touched.
    #[serde(default)]
    pub gpu: Option<Gpu>,
}

impl Default for OcrChoice {
    fn default() -> Self {
        OcrChoice {
            model: OcrModel::Tiny,
            gpu: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelState {
    Ready,
    Missing,
    Fetching,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelView {
    pub model: OcrModel,
    /// All its files, also those that come with the app.
    pub size: u64,
    #[serde(flatten)]
    pub presence: Presence,
}

/// Whether a model is on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Presence {
    pub state: ModelState,
    /// How much of `bytes` has arrived, also when it is not fetched right now.
    pub bytes_here: u64,
    /// How much is fetched for it, 0 for the one that comes with the app.
    pub bytes: u64,
}

/// A page without letters in its PDF.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ScannedPage {
    pub page: i32,
    /// What it was read with last, `None` when nothing has read it.
    pub model: Option<OcrModel>,
}

/// Words that the correction reads in another way than the model.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CorrectedWords {
    pub bounds: Bounds,
    pub read: String,
    pub corrected: String,
    /// Whether the corrected ones count.
    pub applies: bool,
}

/// A part of a page, in points.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct PageArea {
    pub page: i32,
    pub area: Bounds,
}

struct Loaded {
    model: OcrModel,
    gpu: Option<Gpu>,
    engine: Engine,
    used: Instant,
}

struct Fetching {
    bytes_here: u64,
    stop: Arc<Notify>,
}

pub(crate) struct Machine {
    folders: Folders,
    choice_file: PathBuf,
    loaded: Arc<tokio::sync::Mutex<Option<Loaded>>>,
    fetching: Mutex<HashMap<Fetchable, Fetching>>,
    formulas: formula::Kept,
    in_background: formula::InBackground,
    meanings: meaning::Kept,
    translation: translation::Kept,
    performance_file: PathBuf,
    is_fast: AtomicBool,
    /// Held by the one model that may be in memory.
    alone: Arc<tokio::sync::Mutex<()>>,
    translation_ended: Notify,
}

const CHOICE_FILE: &str = "ocr.json";
/// The allocator of glibc keeps the hundreds of megabytes of a model for itself after they are freed.
fn return_freed_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: it takes no pointer and may be called at any time from any thread.
    unsafe {
        libc::malloc_trim(0);
    }
}

/// How long a model stays in memory for the next page.
const STAYS: Duration = Duration::from_secs(20);

impl Machine {
    pub fn new(shipped: Option<PathBuf>, app_config_dir: &Path) -> Machine {
        let performance_file = app_config_dir.join(resources::PERFORMANCE_FILE);
        // One that cannot be read is chosen again in the settings.
        let performance = resources::stored_performance(&performance_file).unwrap_or_default();
        Machine {
            folders: Folders::new(shipped, app_config_dir),
            choice_file: app_config_dir.join(CHOICE_FILE),
            loaded: Default::default(),
            fetching: Default::default(),
            formulas: Default::default(),
            in_background: Default::default(),
            meanings: Default::default(),
            translation: Default::default(),
            performance_file,
            is_fast: (performance == Performance::Fast).into(),
            alone: Default::default(),
            translation_ended: Notify::new(),
        }
    }

    fn fetching(&self) -> MutexGuard<'_, HashMap<Fetchable, Fetching>> {
        self.fetching.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn require(&self, model: Fetchable) -> Result<(), CoreError> {
        match self.folders.has(model) {
            true => Ok(()),
            false => Err(CoreError::InvalidInput(format!(
                "the model {} is not on this machine",
                model.name()
            ))),
        }
    }

    fn presence(&self, model: Fetchable) -> Presence {
        let bytes = self.folders.bytes(model);
        let (state, bytes_here) = match self.fetching().get(&model) {
            Some(fetching) => (ModelState::Fetching, fetching.bytes_here),
            None if self.folders.has(model) => (ModelState::Ready, bytes),
            None => (ModelState::Missing, self.folders.bytes_here(model)),
        };
        Presence {
            state,
            bytes_here,
            bytes,
        }
    }

    /// Tells how many bytes of how many are here.
    pub async fn fetch_named(&self, name: &str, tell: impl Fn(u64, u64)) -> Result<(), CoreError> {
        let model = Fetchable::named(name)?;
        let bytes = self.presence(model).bytes;
        self.folders.fetch(model, |here| tell(here, bytes)).await
    }

    async fn fetch(&self, model: Fetchable) -> Result<(), CoreError> {
        let stop = Arc::new(Notify::new());
        {
            let mut fetching = self.fetching();
            if fetching.contains_key(&model) {
                return Err(CoreError::InvalidInput(format!(
                    "the model {} is being fetched already",
                    model.name()
                )));
            }
            let stop = stop.clone();
            let bytes_here = 0;
            fetching.insert(model, Fetching { bytes_here, stop });
        }
        let here = |bytes| {
            if let Some(fetching) = self.fetching().get_mut(&model) {
                fetching.bytes_here = bytes;
            }
        };
        let fetched = tokio::select! {
            fetched = self.folders.fetch(model, here) => fetched,
            _ = stop.notified() => Ok(()),
        };
        self.fetching().remove(&model);
        fetched
    }

    fn stop_fetching(&self, model: Fetchable) {
        if let Some(fetching) = self.fetching().get(&model) {
            fetching.stop.notify_one();
        }
    }
}

pub struct Ocr<'a> {
    core: &'a Core,
}

impl Core {
    pub fn ocr(&self) -> Ocr<'_> {
        Ocr { core: self }
    }
}

impl Ocr<'_> {
    pub fn choice(&self) -> Result<OcrChoice, CoreError> {
        let path = &self.core.ocr_machine().choice_file;
        match std::fs::read(path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(OcrChoice::default()),
            Err(e) => Err(io_at(path, e)),
        }
    }

    /// The GPUs that can read. Asking loads the library for them, so it is for a user who wants one.
    pub async fn gpus(&self) -> Result<Vec<Gpu>, CoreError> {
        let folders = self.core.ocr_machine().folders.clone();
        tokio::task::spawn_blocking(move || gpu::all(&folders))
            .await
            .map_err(|e| CoreError::Ocr(e.to_string()))?
    }

    /// Fails with `InvalidInput` for a model that is not on this machine.
    pub async fn choose(&self, choice: OcrChoice) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        machine.require(Fetchable::Print(choice.model))?;
        let bytes = serde_json::to_vec_pretty(&choice)?;
        crate::papers::fs::atomic_write(&machine.choice_file, &bytes)?;
        // A page that is being read is finished first, which nobody has to wait for.
        let core = self.core.clone();
        tokio::spawn(async move { core.ocr().unload(|loaded| loaded.gpu != choice.gpu).await });
        Ok(())
    }

    pub fn models(&self) -> Vec<ModelView> {
        let machine = self.core.ocr_machine();
        let view = |model: OcrModel| ModelView {
                size: Fetchable::Print(model).size(),
            model,
            presence: machine.presence(Fetchable::Print(model)),
        };
        OcrModel::ALL.map(view).to_vec()
    }

    /// Brings a model onto this machine and returns when it is here, or when
    /// [`Self::stop_fetching`] ended it.
    pub async fn fetch(&self, model: OcrModel) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        machine.fetch(Fetchable::Print(model)).await
    }

    pub fn stop_fetching(&self, model: OcrModel) {
        let machine = self.core.ocr_machine();
        machine.stop_fetching(Fetchable::Print(model));
    }

    /// Takes a fetched model off this machine. What it has read stays. The one that comes with the
    /// app stays too, and is chosen when the removed one was.
    pub async fn remove(&self, model: OcrModel) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        let choice = self.choice()?;
        if choice.model == model {
            self.choose(OcrChoice {
                model: OcrModel::Tiny,
                ..choice
            })
            .await?;
        }
        let mut loaded = machine.loaded.lock().await;
        *loaded = loaded.take().filter(|loaded| loaded.model != model);
        machine.folders.remove(Fetchable::Print(model))
    }

    /// The pages of a held paper that have no letters in the PDF.
    pub async fn pages(&self, paper_key: &str) -> Result<Vec<ScannedPage>, CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        let texts = self.core.find().pages(paper_key).await?;
        let read: Vec<(i32, String)> =
            sqlx::query_as("SELECT page, model FROM ocr_pages WHERE file = ?")
                .bind(&file)
                .fetch_all(self.core.library()?.store.pool())
                .await?;
        let mut pages: BTreeMap<i32, Option<OcrModel>> = (1..)
            .zip(&texts)
            .filter(|(_, text)| text.trim().is_empty())
            .map(|(page, _)| (page, None))
            .collect();
        for (page, name) in read {
            let known = OcrModel::ALL.into_iter().find(|m| m.as_str() == name);
            pages.insert(page, known);
        }
        let pages = pages.into_iter();
        Ok(pages
            .map(|(page, model)| ScannedPage { page, model })
            .collect())
    }

    /// Reads a page of a held paper, instead of what another model read of it before. From then on its words
    /// are where the letters of a PDF are. Fails with `InvalidInput` for a page that has letters.
    pub async fn read(&self, paper_key: &str, page: i32, model: OcrModel) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        machine.require(Fetchable::Print(model))?;
        if has_letters(&self.core.pdf().printed(paper_key, page).await?) {
            return Err(CoreError::InvalidInput(format!(
                "page {page} has letters of its own"
            )));
        }
        let room = machine.room_for(ModelKind::Scans).await;
        let mut loaded = machine.loaded.clone().lock_owned().await;
        // Two readers of a paper ask for the same page.
        let kept = self.kept(paper_key, page).await?;
        if kept.is_some_and(|(with, lines)| with == model.as_str() && is_whole(&lines, model)) {
            return Ok(());
        }
        let (picture, scale) = self.core.pdf().shades(paper_key, page).await?;
        let folders = self.core.ocr_machine().folders.clone();
        let gpu = self.choice()?.gpu;
        let read = tokio::task::spawn_blocking(move || {
            let _room = room;
            let is_same = |loaded: &Loaded| loaded.model == model && loaded.gpu == gpu;
            *loaded = loaded.take().filter(is_same);
            let loaded = match &mut *loaded {
                Some(loaded) => loaded,
                empty => empty.insert(Loaded {
                    model,
                    engine: Engine::open(&folders, model, gpu.as_ref())?,
                    gpu,
                    used: Instant::now(),
                }),
            };
            let read = loaded.engine.read(&picture);
            loaded.used = Instant::now();
            read
        });
        let read = read.await.map_err(|e| CoreError::Ocr(e.to_string()))??;
        self.forget_model_later();
        let boxes: Vec<Bounds> = read.iter().map(|line| around(&line.corners)).collect();
        let points = |length: f32| length / scale as f32;
        let lines = order::reading_order(&boxes).into_iter().map(|at| {
            let corners = read[at].corners.map(|(x, y)| (points(x), points(y)));
            ReadLine::new(
                corners,
                read[at].letters.clone(),
                read[at].corrected.clone(),
            )
        });
        let lines: Vec<ReadLine> = lines.collect();
        self.keep(paper_key, page, model, &lines).await?;
        if !self.is_left(paper_key, model).await? {
            self.unload(|_| true).await?;
        }
        Ok(())
    }

    /// Whether a page of a paper is still to be read with a model.
    async fn is_left(&self, paper_key: &str, model: OcrModel) -> Result<bool, CoreError> {
        let pages = self.pages(paper_key).await?;
        if pages.iter().any(|page| page.model != Some(model)) {
            return Ok(true);
        }
        let file = self.core.find().file_of(paper_key).await?;
        // The page that was read the longest ago is the likeliest to be left.
        let mut kept = sqlx::query_scalar::<_, String>(
            "SELECT lines FROM ocr_pages WHERE file = ? ORDER BY read_at",
        )
        .bind(&file)
        .fetch_all(self.core.library()?.store.pool())
        .await?
        .into_iter();
        kept.try_fold(false, |is_left, lines| {
            Ok(is_left || !is_whole(&serde_json::from_str::<Vec<ReadLine>>(&lines)?, model))
        })
    }

    /// Gives back the memory of the model that is loaded, also that of the GPU.
    async fn unload(&self, is_unwanted: impl Fn(&Loaded) -> bool) -> Result<(), CoreError> {
        let mut loaded = self.core.ocr_machine().loaded.clone().lock_owned().await;
        if !loaded.as_ref().is_some_and(is_unwanted) {
            return Ok(());
        }
        let unload = move || {
            *loaded = None;
            return_freed_memory();
        };
        tokio::task::spawn_blocking(unload)
            .await
            .map_err(|e| CoreError::Ocr(e.to_string()))
    }

    fn forget_model_later(&self) {
        if self.core.ocr_machine().performance() == Performance::Fast {
            return;
        }
        let loaded = self.core.ocr_machine().loaded.clone();
        tokio::spawn(async move {
            tokio::time::sleep(STAYS).await;
            let mut loaded = loaded.lock().await;
            *loaded = loaded.take().filter(|loaded| loaded.used.elapsed() < STAYS);
            if loaded.is_none() {
                return_freed_memory();
            }
        });
    }

    async fn keep(
        &self,
        paper_key: &str,
        page: i32,
        model: OcrModel,
        lines: &[ReadLine],
    ) -> Result<(), CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        let mut tx = self.core.library()?.store.begin().await?;
        sqlx::query(
            "INSERT OR REPLACE INTO ocr_pages (file, page, model, lines, read_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&file)
        .bind(page)
        .bind(model.as_str())
        .bind(serde_json::to_string(lines)?)
        .bind(now())
        .execute(&mut *tx)
        .await?;
        put_into_text(&mut tx, &file, &[(page, lines)]).await?;
        tx.commit().await?;
        self.core.find().renew(&file);
        self.core.background_queue().again(paper_key);
        Ok(())
    }

    /// The model a page was read with last and what it read, `None` when nothing has read it.
    async fn kept(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<Option<(String, Vec<ReadLine>)>, CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        let kept: Option<(String, String)> =
            sqlx::query_as("SELECT model, lines FROM ocr_pages WHERE file = ? AND page = ?")
                .bind(file)
                .bind(page)
                .fetch_optional(self.core.library()?.store.pool())
                .await?;
        kept.map(|(model, lines)| Ok((model, serde_json::from_str(&lines)?)))
            .transpose()
    }

    /// The words of a page that the correction reads in another way. `None` for a page that was
    /// read without a correction, until it is read again.
    pub async fn corrections(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<Option<Vec<CorrectedWords>>, CoreError> {
        let Some((_, lines)) = self.kept(paper_key, page).await? else {
            return Ok(None);
        };
        let of_line = |line: &ReadLine| {
            let words = |change: &Change| CorrectedWords {
                bounds: line.place_of(change).0,
                read: text_of(&line.letters[change.instead_of.clone()]),
                corrected: text_of(&change.letters),
                applies: change.applies,
            };
            let changes = line.changes.as_ref()?;
            Some(changes.iter().map(words).collect::<Vec<_>>())
        };
        let lines: Option<Vec<_>> = lines.iter().map(of_line).collect();
        Ok(lines.map(|lines| lines.concat()))
    }

    /// Lets the corrected words count, or those that the model read. Without a place that is for
    /// the whole paper, and with one for the words whose middle crosses the area, as the boxes of
    /// lines that follow each other overlap a little.
    pub async fn correct(
        &self,
        paper_key: &str,
        place: Option<PageArea>,
        is_corrected: bool,
    ) -> Result<(), CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        let mut tx = self.core.library()?.store.begin().await?;
        let kept: Vec<(i32, String)> = sqlx::query_as(
            "SELECT page, lines FROM ocr_pages WHERE file = ?1 AND (?2 IS NULL OR page = ?2)",
        )
        .bind(&file)
        .bind(place.map(|place| place.page))
        .fetch_all(&mut *tx)
        .await?;
        let mut changed = Vec::new();
        for (page, lines) in kept {
            let mut lines: Vec<ReadLine> = serde_json::from_str(&lines)?;
            let mut is_changed = false;
            for line in &mut lines {
                let mut changes = line.changes.take();
                for change in changes.iter_mut().flatten() {
                    let middle = line.place_of(change).1;
                    if place.is_none_or(|place| touches(&middle, &place.area)) {
                        is_changed |= change.applies != is_corrected;
                        change.applies = is_corrected;
                    }
                }
                line.changes = changes;
            }
            if is_changed {
                sqlx::query("UPDATE ocr_pages SET lines = ? WHERE file = ? AND page = ?")
                    .bind(serde_json::to_string(&lines)?)
                    .bind(&file)
                    .bind(page)
                    .execute(&mut *tx)
                    .await?;
                changed.push((page, lines));
            }
        }
        let texts: Vec<(i32, &[ReadLine])> = (changed.iter())
            .map(|(page, lines)| (*page, lines.as_slice()))
            .collect();
        put_into_text(&mut tx, &file, &texts).await?;
        tx.commit().await?;
        self.core.find().renew(&file);
        self.core.background_queue().again(paper_key);
        Ok(())
    }

    /// What was read of a page, empty when nothing has read it.
    pub(crate) async fn lines(
        &self,
        paper_key: &str,
        page: i32,
    ) -> Result<Vec<TextLine>, CoreError> {
        let kept = self.kept(paper_key, page).await?;
        Ok(kept.map_or(Vec::new(), |(_, lines)| text_lines(&lines)))
    }
}

/// Whether nothing is missing of what a model can read.
fn is_whole(lines: &[ReadLine], model: OcrModel) -> bool {
    !model.is_corrected() || lines.iter().all(|line| line.changes.is_some())
}

/// Puts the lines of pages into the text of their file that is searched, when it is read already.
async fn put_into_text(
    connection: &mut sqlx::SqliteConnection,
    file: &str,
    read: &[(i32, &[ReadLine])],
) -> Result<(), CoreError> {
    let kept: Option<String> = sqlx::query_scalar("SELECT pages FROM texts WHERE file = ?")
        .bind(file)
        .fetch_optional(&mut *connection)
        .await?;
    let Some(kept) = kept.filter(|_| !read.is_empty()) else {
        return Ok(());
    };
    let mut pages: Vec<String> = serde_json::from_str(&kept)?;
    for (page, lines) in read {
        let at = usize::try_from(page - 1).ok();
        if let Some(text) = at.and_then(|at| pages.get_mut(at)) {
            *text = page_text(&text_lines(lines));
        }
        sqlx::query("DELETE FROM meanings WHERE file = ? AND page = ?")
            .bind(file)
            .bind(page)
            .execute(&mut *connection)
            .await?;
    }
    sqlx::query("UPDATE texts SET pages = ? WHERE file = ?")
        .bind(serde_json::to_string(&pages)?)
        .bind(file)
        .execute(connection)
        .await?;
    Ok(())
}

/// Puts what was read of a file into those of its pages that have no letters.
pub(crate) async fn fill_in(
    connection: &mut sqlx::SqliteConnection,
    file: &str,
    pages: &mut [String],
) -> Result<(), CoreError> {
    if pages.iter().all(|page| !page.trim().is_empty()) {
        return Ok(());
    }
    let read: Vec<(i64, String)> =
        sqlx::query_as("SELECT page, lines FROM ocr_pages WHERE file = ?")
            .bind(file)
            .fetch_all(connection)
            .await?;
    for (page, lines) in read {
        let page = usize::try_from(page - 1)
            .ok()
            .and_then(|at| pages.get_mut(at));
        if let Some(page) = page.filter(|page| page.trim().is_empty()) {
            *page = page_text(&text_lines(&serde_json::from_str::<Vec<ReadLine>>(&lines)?));
        }
    }
    Ok(())
}
