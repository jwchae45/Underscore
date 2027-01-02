//! What is known of the models without anybody having written it down: the name and the licence that the page
//! of each states, and how long each took the last time on this machine.

use super::chosen::{license_name, page_at, page_of, Page};
use super::engine::failed;
use super::model::{Fetchable, FORMULA_PLACES, FORMULA_TEXT, MEANING, TRANSLATION};
use super::service::Asked;
use super::speed::Sample;
use super::{behind, return_freed_memory, Folders, Gpu, Machine, OcrModel};
use crate::apis::Task;
use crate::error::CoreError;
use crate::facade::Core;
use crate::papers::fs::atomic_write;
use flate2::read::ZlibDecoder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::Read;
use std::path::PathBuf;
use std::sync::{Arc, MutexGuard, PoisonError};
use std::time::Duration;
use tokenizers::{EncodeOptions, Tokenizer};

const PAGES: &str = "model-pages.json";
const TIMES: &str = "model-times.json";
const TOKENS: &[u8] = include_bytes!("../../assets/tokens.json.z");
/// One use can be a single letter, which says little of the speed.
const USES: usize = 10;
/// The tokenizer takes a third of a second to open, so it counts several uses at once.
const GATHERING: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelAbout {
    /// On Hugging Face, as `owner/name`.
    pub repository: String,
    /// As its page names the model, and the repository until that was asked.
    pub name: String,
    /// As its page names it, `None` until that was asked.
    pub license: Option<String>,
    /// The length of its vectors, known once it has read a page.
    pub dimensions: Option<i64>,
}

/// How long a model takes, without the time it is loaded in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModelTime {
    pub task: Task,
    /// `None` for a model on this machine.
    pub api_id: Option<String>,
    /// As in [`ModelAbout::name`], or as the API names it.
    pub model: String,
    /// Until the first token of a text, line of a page or vector when it was measured, else until the
    /// first word of the last translation.
    pub ttft_ms: Option<f64>,
    /// For a formula, and for a page of a scan or of passages.
    pub latency_ms: Option<f64>,
    /// Of the text it wrote, or read for the search by meaning, when it was measured, else over its
    /// last uses. Counted with one tokenizer for all models.
    pub tokens_per_second: Option<f64>,
    /// Whether that was measured, with the GPU that scans are read with now.
    pub is_measured: bool,
}

/// How much text one use had, and how long the model took for it from the request to the end.
#[derive(Serialize, Deserialize)]
struct Use {
    tokens: usize,
    ms: f64,
}

/// The same text for all models of a task.
#[derive(Serialize, Deserialize)]
struct Measured {
    #[serde(flatten)]
    of: Use,
    ttft_ms: Option<f64>,
    /// What read a scan, `None` for the processor.
    gpu: Option<Gpu>,
}

/// A use whose text is still to be counted, which is kept nowhere else.
pub(super) struct Uncounted {
    timed: Timed,
    text: String,
    time: Duration,
}

#[derive(Serialize, Deserialize)]
struct KeptTime {
    task: Task,
    /// The id of an API, or the name of a model on this machine as in [`Core::models_about`].
    key: String,
    /// Which model it was, as that of an API or of the user's choice can change.
    model: String,
    ttft_ms: Option<f64>,
    latency_ms: Option<f64>,
    /// The last ones, the newest first.
    #[serde(default)]
    uses: VecDeque<Use>,
    #[serde(default)]
    measured: Option<Measured>,
}

/// Something to be timed.
#[derive(Clone)]
pub(super) struct Timed {
    task: Task,
    key: String,
    model: String,
}

impl Timed {
    /// The name of a model on this machine as in [`Core::models_about`].
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn of_service(task: Task, service: &Asked) -> Timed {
        Timed {
            task,
            key: service.api.clone(),
            model: service.name.clone(),
        }
    }
}

impl Machine {
    fn about_file(&self, name: &str) -> PathBuf {
        self.choice_file.with_file_name(name)
    }

    /// The name here, the repository and the version of every model.
    fn known_models(&self) -> Result<Vec<(Task, String, String, String)>, CoreError> {
        let files = [
            (Task::Formulas, "formulas", &FORMULA_TEXT),
            (Task::Formulas, "formula_places", &FORMULA_PLACES),
            (Task::Meanings, "meanings", &MEANING),
            (Task::Translation, "translation", &TRANSLATION),
        ];
        let scans = OcrModel::ALL.into_iter().filter_map(|model| {
            let (letters, _) = model.letters()?;
            Some((Task::Scans, model.as_str(), letters))
        });
        let all = scans.chain(files);
        let mut all: Vec<_> = all
            .map(|(task, key, file)| {
                (
                    task,
                    key.to_owned(),
                    file.repository().to_owned(),
                    file.id(),
                )
            })
            .collect();
        for (task, key, model) in [
            (Task::Meanings, "own_meanings", Fetchable::Meanings),
            (Task::Translation, "own_translation", Fetchable::Translation),
            (Task::Formulas, "own_formulas", Fetchable::Formulas),
            (
                Task::Scans,
                OcrModel::Own.as_str(),
                Fetchable::Print(OcrModel::Own),
            ),
        ] {
            if let Some(own) = self.folders.kept_choice(model)? {
                all.push((task, key.to_owned(), own.repository.clone(), own.id()));
            }
        }
        Ok(all)
    }

    /// Of the app, or the one of the user's choice in its place.
    pub(super) fn timed_here(&self, model: Fetchable) -> Result<Timed, CoreError> {
        self.timed_in(&self.folders, model)
    }

    pub(super) fn timed_in(&self, folders: &Folders, model: Fetchable) -> Result<Timed, CoreError> {
        let is_own = folders.chosen(model)?.is_some();
        let (task, key) = match model {
            Fetchable::Translation if is_own => (Task::Translation, "own_translation"),
            Fetchable::Meanings if is_own => (Task::Meanings, "own_meanings"),
            Fetchable::Formulas if is_own => (Task::Formulas, "own_formulas"),
            Fetchable::Translation => (Task::Translation, model.name()),
            Fetchable::Meanings => (Task::Meanings, model.name()),
            Fetchable::Formulas | Fetchable::Places => (Task::Formulas, model.name()),
            Fetchable::Print(_) => (Task::Scans, model.name()),
        };
        let mut known = self.known_models()?.into_iter();
        let model = known.find(|(_, name, ..)| name == key);
        Ok(Timed {
            task,
            key: key.to_owned(),
            model: model.map(|(.., version)| version).unwrap_or_default(),
        })
    }

    fn read_about<T: Default + serde::de::DeserializeOwned>(&self, name: &str) -> T {
        // All of it can be found out again.
        let kept = std::fs::read(self.about_file(name)).ok();
        let kept = kept.and_then(|kept| serde_json::from_slice(&kept).ok());
        kept.unwrap_or_default()
    }

    fn keep_time(&self, timed: Timed, set: impl FnOnce(&mut KeptTime)) {
        let _one = self.about.lock().unwrap_or_else(PoisonError::into_inner);
        let mut times: Vec<KeptTime> = self.read_about(TIMES);
        let Timed { task, key, model } = timed;
        let mut before = times.iter();
        let before = before.position(|time| (time.task, &time.key) == (task, &key));
        let before = before.map(|at| times.remove(at));
        let mut time = before
            .filter(|time| time.model == model)
            .unwrap_or(KeptTime {
                task,
                key,
                model,
                ttft_ms: None,
                latency_ms: None,
                uses: VecDeque::new(),
                measured: None,
            });
        set(&mut time);
        times.push(time);
        // A time that is not kept does not stop the work it was taken of.
        if let Ok(times) = serde_json::to_vec_pretty(&times) {
            let _ = atomic_write(&self.about_file(TIMES), &times);
        }
    }

    pub(super) fn took(
        self: &Arc<Self>,
        timed: Timed,
        latency: Duration,
        text: String,
        time: Duration,
    ) {
        self.keep_time(timed.clone(), |kept| kept.latency_ms = Some(in_ms(latency)));
        self.wrote(timed, text, time);
    }

    pub(super) fn began_after(&self, timed: Timed, ttft: Duration) {
        self.keep_time(timed, |kept| kept.ttft_ms = Some(in_ms(ttft)));
    }

    pub(super) fn wrote(self: &Arc<Self>, timed: Timed, text: String, time: Duration) {
        let mut uncounted = self.uncounted();
        uncounted.push(Uncounted { timed, text, time });
        if uncounted.len() == 1 {
            let machine = self.clone();
            std::thread::spawn(move || {
                behind::step_back();
                std::thread::sleep(GATHERING);
                machine.count()
            });
        }
    }

    pub(super) fn keep_measured(
        &self,
        timed: Timed,
        sample: &Sample,
        gpu: Option<Gpu>,
    ) -> Result<(), CoreError> {
        let tokens = count_of(&tokenizer()?, timed.task, &sample.text)?;
        let of = Use {
            tokens,
            ms: in_ms(sample.time),
        };
        let ttft_ms = sample.ttft.map(in_ms);
        let measured = Measured { of, ttft_ms, gpu };
        self.keep_time(timed, |kept| kept.measured = Some(measured));
        Ok(())
    }

    fn uncounted(&self) -> MutexGuard<'_, Vec<Uncounted>> {
        let uncounted = self.uncounted.lock();
        uncounted.unwrap_or_else(PoisonError::into_inner)
    }

    fn count(&self) -> Result<(), CoreError> {
        let uncounted = std::mem::take(&mut *self.uncounted());
        if uncounted.is_empty() {
            return Ok(());
        }
        let tokens = tokenizer()?;
        for Uncounted { timed, text, time } in uncounted {
            let tokens = count_of(&tokens, timed.task, &text)?;
            let ms = in_ms(time);
            self.keep_time(timed, |kept| {
                kept.uses.truncate(USES - 1);
                kept.uses.push_front(Use { tokens, ms });
            });
        }
        drop(tokens);
        return_freed_memory();
        Ok(())
    }
}

impl KeptTime {
    /// With the GPU that scans are read with now.
    fn measured_on(&self, gpu: Option<&Gpu>) -> Option<&Measured> {
        let measured = self.measured.as_ref();
        measured.filter(|one| self.task != Task::Scans || one.gpu.as_ref() == gpu)
    }

    fn tokens_per_second(&self, gpu: Option<&Gpu>) -> Option<f64> {
        let uses: Vec<&Use> = match self.measured_on(gpu) {
            Some(one) => vec![&one.of],
            None => self.uses.iter().collect(),
        };
        let tokens: usize = uses.iter().map(|one| one.tokens).sum();
        let ms: f64 = uses.iter().map(|one| one.ms).sum();
        (tokens > 0 && ms > 0.0).then(|| tokens as f64 * 1000.0 / ms)
    }
}

/// The tokenizer that counts for all models, see `tokens-LICENSE.txt`.
fn tokenizer() -> Result<Tokenizer, CoreError> {
    let mut json = Vec::new();
    ZlibDecoder::new(TOKENS).read_to_end(&mut json)?;
    tokenizers::from_bytes(json).map_err(failed)
}

fn count_of(tokens: &Tokenizer, task: Task, text: &str) -> Result<usize, CoreError> {
    // Some models write a space between all parts of a formula.
    let text = match task {
        Task::Formulas => text.split_whitespace().collect(),
        _ => text.to_owned(),
    };
    let options = EncodeOptions::no_specials();
    let parts = tokens.encode(text.as_str(), &options).wait();
    let parts = parts.map_err(failed)?;
    Ok(parts.iter().map(|part| part.ids().len()).sum())
}

fn in_ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

impl Core {
    /// What is known without the network, by a name for each model.
    pub async fn models_about(&self) -> Result<BTreeMap<String, ModelAbout>, CoreError> {
        let machine = self.ocr_machine();
        let pages: BTreeMap<String, Page> = machine.read_about(PAGES);
        let mut all = BTreeMap::new();
        for (task, key, repository, version) in machine.known_models()? {
            let dimensions = match task {
                Task::Meanings => self.meanings().length_of(&version).await?,
                _ => None,
            };
            let about = ModelAbout {
                name: name_of(&repository, &pages),
                license: pages
                    .get(&repository)
                    .and_then(|page| page.license.as_deref().map(license_name)),
                repository,
                dimensions,
            };
            all.insert(key, about);
        }
        Ok(all)
    }

    /// Asks the pages of the models that were not asked yet for their names and licences, and gives
    /// what [`Self::models_about`] does then.
    pub async fn ask_licenses(&self) -> Result<BTreeMap<String, ModelAbout>, CoreError> {
        let machine = self.ocr_machine();
        let pages: BTreeMap<String, Page> = machine.read_about(PAGES);
        let all = machine.known_models()?.into_iter();
        // Two models can be of one repository.
        let all: BTreeSet<String> = all.map(|(_, _, repository, _)| repository).collect();
        let mut asked = tokio::task::JoinSet::new();
        for repository in all.into_iter().filter(|one| !pages.contains_key(one)) {
            asked.spawn(async move { (page_of(&repository).await, repository) });
        }
        let answers = asked.join_all().await;
        {
            let _one = machine.about.lock().unwrap_or_else(PoisonError::into_inner);
            let mut pages: BTreeMap<String, Page> = machine.read_about(PAGES);
            // One that could not be asked is asked the next time.
            for (page, repository) in answers {
                pages.extend(page.ok().map(|page| (repository, page)));
            }
            let pages = serde_json::to_vec_pretty(&pages)?;
            atomic_write(&machine.about_file(PAGES), &pages)?;
        }
        self.models_about().await
    }

    /// The last times of the models that are there now. A use counts in them some seconds later.
    pub async fn model_times(&self) -> Result<Vec<ModelTime>, CoreError> {
        let machine = self.ocr_machine();
        let here = machine.known_models()?;
        let apis = self.apis().kept().await?;
        let pages: BTreeMap<String, Page> = machine.read_about(PAGES);
        let gpu = self.ocr().choice()?.gpu;
        let view = |time: KeptTime| {
            let tokens_per_second = time.tokens_per_second(gpu.as_ref());
            let measured_ttft = time.measured_on(gpu.as_ref()).and_then(|one| one.ttft_ms);
            let mut of_apis = apis.iter();
            let api = of_apis.find(|api| api.id == time.key && api.model_name() == time.model);
            let mut here = here.iter();
            let own = here.find(|(_, key, _, model)| (key, model) == (&time.key, &time.model));
            Some(ModelTime {
                task: time.task,
                model: match (api, own) {
                    (Some(api), _) => api.model.clone()?,
                    (None, Some((_, _, repository, _))) => name_of(repository, &pages),
                    (None, None) => return None,
                },
                api_id: api.map(|api| api.id.clone()),
                ttft_ms: measured_ttft.or(time.ttft_ms),
                latency_ms: time.latency_ms,
                tokens_per_second,
                is_measured: measured_ttft.is_some(),
            })
        };
        let times: Vec<KeptTime> = machine.read_about(TIMES);
        Ok(times.into_iter().filter_map(view).collect())
    }
}

/// A model the app was made with, for the installer, which offers to fetch it.
pub struct OfferedModel {
    /// What [`crate::Models::fetch`] knows it by.
    pub key: &'static str,
    /// As its page names it.
    pub name: String,
    /// As its page names it.
    pub license: String,
    /// Of all that is fetched for it.
    pub bytes: u64,
}

/// Fails when the page of one cannot be asked or names no licence.
pub async fn offered_models() -> Result<Vec<OfferedModel>, CoreError> {
    let mut models = Vec::new();
    for (model, file) in [
        (Fetchable::Translation, &TRANSLATION),
        (Fetchable::Formulas, &FORMULA_TEXT),
        (Fetchable::Meanings, &MEANING),
    ] {
        let repository = file.repository();
        let page = page_at(repository, file.revision()).await?;
        let pages = BTreeMap::from([(repository.to_owned(), page)]);
        let license = pages[repository].license.as_deref().map(license_name);
        models.push(OfferedModel {
            key: model.name(),
            name: name_of(repository, &pages),
            license: license
                .ok_or_else(|| CoreError::Network(format!("{repository} names no licence")))?,
            bytes: model.offered_bytes(),
        });
    }
    Ok(models)
}

fn name_of(repository: &str, pages: &BTreeMap<String, Page>) -> String {
    let stated = pages.get(repository).and_then(|page| page.model.as_deref());
    let name = stated.or_else(|| repository.rsplit('/').next());
    name.unwrap_or_default().to_owned()
}
