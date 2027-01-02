//! Measures how fast the models on this machine are, each with the same text.

use super::about::Timed;
use super::engine::{environment, failed};
use super::model::{Fetchable, Folders};
use super::resources::ModelKind;
use super::{formula, meaning, translation, Gpu, Loaded, Machine, OcrModel};
use crate::apis::Task;
use crate::error::CoreError;
use crate::facade::Core;
use image::{load_from_memory, GrayImage};
use ort::session::RunOptions;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, Notify};

/// A passage on each line.
const TEXT: &str = include_str!("../../assets/speed/text.txt");
/// The same passages, as a page is drawn for the models.
const PAGE: &[u8] = include_bytes!("../../assets/speed/page.png");
const FORMULAS: [&[u8]; 4] = [
    include_bytes!("../../assets/speed/formula-1.png"),
    include_bytes!("../../assets/speed/formula-2.png"),
    include_bytes!("../../assets/speed/formula-3.png"),
    include_bytes!("../../assets/speed/formula-4.png"),
];

#[derive(Default)]
pub(super) struct Measuring {
    /// Two at the same time would slow each other.
    alone: Mutex<()>,
    stops: std::sync::Mutex<HashMap<Task, Arc<Notify>>>,
}

impl Measuring {
    fn stops(&self) -> MutexGuard<'_, HashMap<Task, Arc<Notify>>> {
        self.stops.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The run of a model, which whoever started it may not wait for any more.
pub(super) struct Run {
    pub options: RunOptions,
    is_stopped: AtomicBool,
}

impl Run {
    pub fn goes_on(&self) -> bool {
        !self.is_stopped.load(Ordering::SeqCst)
    }

    /// Fails when nobody waits for the rest.
    pub fn require(&self) -> Result<(), CoreError> {
        match self.goes_on() {
            true => Ok(()),
            false => Err(failed("it was stopped")),
        }
    }
}

struct StopsWhenDropped(Arc<Run>);

impl Drop for StopsWhenDropped {
    fn drop(&mut self) {
        self.0.is_stopped.store(true, Ordering::SeqCst);
        // It fails for no run that is under way.
        let _ = self.0.options.terminate();
    }
}

/// What a model did once it was ready.
pub(super) struct Sample {
    /// What it wrote, or read for the search by meaning.
    pub text: String,
    /// Until the first token of a text, line of a page or vector.
    pub ttft: Option<Duration>,
    pub time: Duration,
}

/// When a model had the first of what it was asked for.
#[derive(Default)]
pub(super) struct First(OnceLock<Instant>);

impl First {
    /// Counts only the first time.
    pub fn is_here(&self) {
        self.0.get_or_init(Instant::now);
    }

    pub fn after(&self, began: Instant) -> Option<Duration> {
        self.0.get().map(|first| *first - began)
    }
}

/// A model that is on this machine, whether it is chosen or not.
struct Measured {
    model: Fetchable,
    folders: Folders,
    timed: Timed,
}

pub struct Speed<'a> {
    core: &'a Core,
}

impl Core {
    pub fn speed(&self) -> Speed<'_> {
        Speed { core: self }
    }
}

impl Speed<'_> {
    /// Measures the models of a task that are on this machine, one after the other, or `only` that
    /// one, and tells the name of each as in [`Core::models_about`] before it. What the user asks of any model goes
    /// first, and the one that was being measured begins anew. [`Core::model_times`] has the
    /// results. Returns when all are measured, or when [`Self::stop`] ended it.
    pub async fn measure(
        &self,
        task: Task,
        only: Option<&str>,
        tell: impl Fn(&str),
    ) -> Result<(), CoreError> {
        let measuring = &self.core.ocr_machine().measuring;
        let stop = Arc::new(Notify::new());
        measuring.stops().insert(task, stop.clone());
        let all = async {
            let _alone = measuring.alone.lock().await;
            let mut models = self.models(task)?;
            models.retain(|model| only.is_none_or(|only| only == model.timed.key()));
            for model in models {
                tell(model.timed.key());
                self.measure_one(model).await?;
            }
            Ok(())
        };
        tokio::select! {
            done = all => done,
            () = stop.notified() => Ok(()),
        }
    }

    pub fn stop(&self, task: Task) {
        if let Some(stop) = self.core.ocr_machine().measuring.stops().get(&task) {
            stop.notify_one();
        }
    }

    fn models(&self, task: Task) -> Result<Vec<Measured>, CoreError> {
        let machine = self.core.ocr_machine();
        let all: Vec<(Fetchable, bool)> = match task {
            Task::Scans => {
                let of_app = OcrModel::ALL.map(|model| (Fetchable::Print(model), false));
                let own = (Fetchable::Print(OcrModel::Own), true);
                of_app.into_iter().chain([own]).collect()
            }
            Task::Translation => [false, true]
                .map(|own| (Fetchable::Translation, own))
                .into(),
            Task::Formulas => [false, true].map(|own| (Fetchable::Formulas, own)).into(),
            Task::Meanings => [false, true].map(|own| (Fetchable::Meanings, own)).into(),
        };
        let mut here = Vec::new();
        for (model, is_own) in all {
            if is_own && machine.folders.kept_choice(model)?.is_none() {
                continue;
            }
            let folders = machine.folders.taking(model, is_own);
            if folders.has(model) {
                here.push(Measured {
                    timed: machine.timed_in(&folders, model)?,
                    model,
                    folders,
                });
            }
        }
        Ok(here)
    }

    async fn measure_one(&self, measured: Measured) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        let (_held, mut users) = machine.hold_background();
        let gpu = self.core.ocr().choice()?.gpu;
        let gpu = gpu.filter(|_| matches!(measured.model, Fetchable::Print(_)));
        let sample = loop {
            // Whoever waits for a model beside this one.
            let _ = users.wait_for(|count| *count <= 1).await;
            tokio::select! {
                biased;
                _ = users.changed() => {}
                sample = self.sample(&measured, gpu.clone()) => break sample?,
            }
        };
        let (machine, timed) = (machine.clone(), measured.timed);
        let keep = move || machine.keep_measured(timed, &sample, gpu);
        tokio::task::spawn_blocking(keep).await.map_err(failed)?
    }

    async fn sample(&self, measured: &Measured, gpu: Option<Gpu>) -> Result<Sample, CoreError> {
        let machine = self.core.ocr_machine();
        machine.quiet().await;
        let (model, folders) = (measured.model, measured.folders.clone());
        match model {
            Fetchable::Translation => {
                let kept = &machine.translation.model;
                let sample = move |run: &Run| translation::sample(&folders, passages()[0], run);
                machine.alone_with(measured, kept, sample).await
            }
            Fetchable::Meanings => {
                let sample = move |run: &Run| meaning::sample(&folders, &passages(), run);
                machine
                    .alone_with(measured, &machine.meanings, sample)
                    .await
            }
            Fetchable::Formulas | Fetchable::Places => {
                let sample = move |run: &Run| {
                    let pictures = FORMULAS.into_iter().map(picture_of);
                    let pictures = pictures.collect::<Result<Vec<_>, _>>()?;
                    formula::sample(&folders, pictures, run)
                };
                machine
                    .alone_with(measured, &machine.formulas, sample)
                    .await
            }
            Fetchable::Print(model) => {
                let sample = move |run: &Run| {
                    let page = picture_of(PAGE)?;
                    let mut loaded = Loaded::open(&folders, model, gpu)?;
                    loaded.engine.read(&page, &First::default())?;
                    run.require()?;
                    let first = First::default();
                    let began = Instant::now();
                    let lines = loaded.engine.read(&page, &first)?;
                    let time = began.elapsed();
                    let lines = lines.iter().map(|line| super::text_of(&line.letters));
                    Ok(Sample {
                        text: lines.collect::<Vec<_>>().join("\n"),
                        ttft: first.after(began),
                        time,
                    })
                };
                machine.alone_with(measured, &machine.loaded, sample).await
            }
        }
    }
}

impl Machine {
    /// Runs a model that leaves the memory afterwards, in the place of the one of its kind that is
    /// kept there.
    async fn alone_with<T: Send + 'static>(
        self: &Arc<Self>,
        measured: &Measured,
        kept: &Arc<Mutex<Option<T>>>,
        work: impl FnOnce(&Run) -> Result<Sample, CoreError> + Send + 'static,
    ) -> Result<Sample, CoreError> {
        let model = measured.model;
        let files = measured.folders.bytes(model);
        let room = loop {
            self.free(ModelKind::of(model)).await;
            if let Some(room) = self.room_for(model, files, kept).await {
                break room;
            }
        };
        let place = kept.clone().lock_owned().await;
        // The options of a run are made by the library that this loads.
        environment(&self.folders)?;
        let run = Arc::new(Run {
            options: RunOptions::new().map_err(failed)?,
            is_stopped: AtomicBool::new(false),
        });
        let _stops = StopsWhenDropped(run.clone());
        let done = tokio::task::spawn_blocking(move || {
            let done = work(&run);
            super::return_freed_memory();
            drop((place, room));
            done
        });
        done.await.map_err(failed)?
    }
}

fn passages() -> Vec<&'static str> {
    TEXT.lines().collect()
}

fn picture_of(png: &[u8]) -> Result<GrayImage, CoreError> {
    Ok(load_from_memory(png).map_err(failed)?.to_luma8())
}
