//! Models of the user's choice from Hugging Face, in place of the ones the app was made with.

use super::engine::{failed, LINE_HEIGHT};
use super::table::{Head, TIED};
use super::model::{Fetchable, HUB};
use super::written::Manner;
use super::Presence;
use crate::error::CoreError;
use crate::facade::Core;
use minijinja::syntax::SyntaxConfig;
use minijinja::{context, Environment, ErrorKind};
use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::time::Duration;
use yaml_rust2::{Yaml, YamlLoader};

/// What a model of the user's choice is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Meanings,
    Translation,
    Formulas,
}

impl Purpose {
    pub(super) fn fetchable(self) -> Fetchable {
        match self {
            Purpose::Meanings => Fetchable::Meanings,
            Purpose::Translation => Fetchable::Translation,
            Purpose::Formulas => Fetchable::Formulas,
        }
    }
}

/// One of the models in a repository, which often has the same in several precisions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Offer {
    /// Of a model for formulas the half that sees the picture.
    pub file: String,
    /// How much is fetched for it.
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Offers {
    pub repository: String,
    /// As its page names it.
    pub license: Option<String>,
    /// The smallest first.
    pub models: Vec<Offer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModelChoice {
    pub repository: String,
    pub file: String,
}

/// A model that can do a task on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LocalModel {
    /// `None` for the one the app was made with.
    pub chosen: Option<ModelChoice>,
    pub is_used: bool,
    #[serde(flatten)]
    pub presence: Presence,
}

/// What is kept of a choice, so that the model is used without asking the network again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Chosen {
    pub repository: String,
    pub revision: String,
    pub file: String,
    /// The first is the model, the last its tokenizer when it has one.
    pub files: Vec<ChosenFile>,
    pub how: How,
    /// The one the app was made with is used again, and this one stays on the machine.
    #[serde(default)]
    pub is_set_aside: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct ChosenFile {
    /// In the repository.
    pub path: String,
    pub bytes: u64,
    /// Hugging Face tells it of large files only.
    pub sha256: Option<String>,
}

/// How a model is used, as its repository states it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "purpose", rename_all = "snake_case")]
pub(super) enum How {
    Meanings {
        /// `None` when it is not stated, which only matters for a model that does not do it itself.
        pooling: Option<Pooling>,
        /// What stands before a question and before what may answer it.
        question: String,
        answer: String,
    },
    Translation {
        /// What stands before and after a question.
        before: String,
        after: String,
        /// The tokens that end an answer.
        ends: Vec<u32>,
        /// The model only translates: what stands before asks for it already.
        #[serde(default)]
        only_translates: bool,
        /// The model takes the vectors of the tokens, which its last step has.
        #[serde(default)]
        takes_vectors: bool,
        /// How long the vectors are that it keeps of what it has read.
        #[serde(default)]
        kept_length: Option<usize>,
    },
    Scans {
        /// As [`super::OcrModel::letters`] has it.
        alphabet: String,
    },
    Formulas {
        /// The half that writes, by its name in the folder.
        writer: String,
        manner: Manner,
    },
}

/// How the vectors of the tokens become the one of their text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Pooling {
    First,
    Last,
    Mean,
}

impl Chosen {
    /// A model that reads lines, in the form of PaddleOCR.
    pub async fn for_scans(repository: &str, file: &str) -> Result<Chosen, CoreError> {
        let own = Repository::ask(repository).await?;
        let files = own.parts(file);
        if files.is_empty() {
            return Err(refused(format!("{} lacks {file}", own.name)));
        }
        own.require_usual_names(&files)?;
        let alphabet = own.alphabet().await?;
        Ok(Chosen {
            repository: own.name,
            revision: own.revision,
            file: file.to_owned(),
            files,
            how: How::Scans { alphabet },
            is_set_aside: false,
        })
    }

    /// The name of a model, another one for each version of it.
    pub fn id(&self) -> String {
        format!("{}@{}/{}", self.repository, self.revision, self.file)
    }
}

impl ChosenFile {
    /// Models name their weights without a folder, so all files of a model lie in one.
    pub fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

pub struct ModelChoices<'a> {
    core: &'a Core,
}

impl Core {
    pub fn model_choices(&self) -> ModelChoices<'_> {
        ModelChoices { core: self }
    }
}

impl ModelChoices<'_> {
    /// The repositories on Hugging Face that have a text in their name and models in this format,
    /// the most fetched first.
    pub async fn repositories(&self, text: &str) -> Result<Vec<String>, CoreError> {
        #[derive(Deserialize)]
        struct Found {
            id: String,
        }
        let asked = [
            ("search", text.trim()),
            ("filter", "onnx"),
            ("sort", "downloads"),
            ("limit", "20"),
        ];
        let url = reqwest::Url::parse_with_params(&format!("{HUB}/api/models"), asked)
            .map_err(|e| CoreError::InvalidInput(e.to_string()))?;
        let found: Vec<Found> = serde_json::from_str(&text_of(text, url.as_str()).await?)?;
        Ok(found.into_iter().map(|found| found.id).collect())
    }

    /// The models of a repository, named as `owner/name` or by the address of its page. Fails with
    /// `UnknownRepository` when it is not public, with `NoOnnxModel` when it has none in this format.
    /// For formulas these are models of two halves, one that sees and one that writes.
    pub async fn offers(
        &self,
        repository: &str,
        purpose: Option<Purpose>,
    ) -> Result<Offers, CoreError> {
        let repository = Repository::ask(repository).await?;
        let graphs = repository
            .files
            .iter()
            .filter(|file| file.rfilename.ends_with(".onnx"));
        let offer = |graph: &HubFile| {
            let file = &graph.rfilename;
            let mut parts = repository.parts(file);
            if purpose == Some(Purpose::Formulas) {
                parts.extend(repository.parts(&repository.writer_for(file)?));
            }
            Some(Offer {
                file: file.clone(),
                bytes: parts.iter().map(|part| part.bytes).sum(),
            })
        };
        let mut models: Vec<Offer> = graphs.filter_map(offer).collect();
        if models.is_empty() {
            return Err(CoreError::NoOnnxModel(repository.name));
        }
        models.sort_by_key(|offer| offer.bytes);
        Ok(Offers {
            license: repository.license().as_deref().map(license_name),
            repository: repository.name,
            models,
        })
    }

    /// `None` for the one the app was made with.
    pub fn chosen(&self, purpose: Purpose) -> Result<Option<ModelChoice>, CoreError> {
        let chosen = self
            .core
            .ocr_machine()
            .folders
            .chosen(purpose.fetchable())?;
        Ok(chosen.map(
            |Chosen {
                 repository, file, ..
             }| ModelChoice { repository, file },
        ))
    }

    /// Takes a model of a repository in place of the one before, which leaves this machine when it
    /// was one of the user's choice too. The new one is to be fetched then. Fails with
    /// `IncompleteModel` when its repository does not state how it is used.
    pub async fn choose(
        &self,
        purpose: Purpose,
        repository: &str,
        file: &str,
    ) -> Result<(), CoreError> {
        let own = Repository::ask(repository).await?;
        let mut files = own.parts(file);
        let tokenizer = own
            .files
            .iter()
            .find(|one| one.rfilename == "tokenizer.json");
        let Some(tokenizer) = tokenizer.filter(|_| !files.is_empty()) else {
            let name = &own.name;
            return Err(refused(format!(
                "{name} lacks {file} or its tokenizer.json"
            )));
        };
        if purpose == Purpose::Formulas {
            let writer = own.writer_for(file).ok_or_else(|| {
                refused(format!("{file} of {} is not half of a model that writes", own.name))
            })?;
            files.extend(own.parts(&writer));
        }
        files.push(tokenizer.into());
        own.require_usual_names(&files)?;
        // A converted model often leaves out what the one it was made from states.
        let base = match own.base_model() {
            Some(base) => if_public(Repository::ask(&base).await)?,
            None => None,
        };
        let stated = Stated { own, base };
        let how = match purpose {
            Purpose::Meanings => stated.meanings().await?,
            Purpose::Translation => stated.translation(file).await?,
            Purpose::Formulas => stated.formulas(file).await?,
        };
        let chosen = Chosen {
            repository: stated.own.name,
            revision: stated.own.revision,
            file: file.to_owned(),
            files,
            how,
            is_set_aside: false,
        };
        self.put(purpose, Some(&chosen)).await
    }

    /// The model the app was made with, then the one of the user's choice.
    pub fn on_this_machine(&self, purpose: Purpose) -> Result<Vec<LocalModel>, CoreError> {
        let machine = self.core.ocr_machine();
        let (model, folders) = (purpose.fetchable(), &machine.folders);
        let own = folders.kept_choice(model)?;
        let is_own_used = own.as_ref().is_some_and(|own| !own.is_set_aside);
        let of = |choice: Option<&Chosen>| {
            let is_used = choice.is_some() == is_own_used;
            let presence = match is_used {
                true => machine.presence(model),
                false => folders.presence_of(model, choice),
            };
            LocalModel {
                chosen: choice.map(|own| ModelChoice {
                    repository: own.repository.clone(),
                    file: own.file.clone(),
                }),
                is_used,
                presence,
            }
        };
        let mut all = vec![of(None)];
        all.extend(own.as_ref().map(|own| of(Some(own))));
        Ok(all)
    }

    /// Uses the model of the user's choice, or the one the app was made with, and keeps the other.
    pub async fn use_own(&self, purpose: Purpose, is_own: bool) -> Result<(), CoreError> {
        self.unload(purpose).await;
        let folders = &self.core.ocr_machine().folders;
        folders.set_aside(purpose.fetchable(), !is_own)?;
        self.core.background_queue().wake();
        Ok(())
    }

    /// Takes the files of one of the two off this machine. The other is used then, if this one was.
    pub async fn remove(&self, purpose: Purpose, is_own: bool) -> Result<(), CoreError> {
        if is_own {
            return self.unchoose(purpose).await;
        }
        let model = purpose.fetchable();
        let folders = &self.core.ocr_machine().folders;
        if folders.chosen(model)?.is_none() {
            self.unload(purpose).await;
        }
        folders.remove_of(model, None)
    }

    /// Goes back to the model the app was made with, and takes the other off this machine.
    pub async fn unchoose(&self, purpose: Purpose) -> Result<(), CoreError> {
        self.put(purpose, None).await
    }

    async fn put(&self, purpose: Purpose, chosen: Option<&Chosen>) -> Result<(), CoreError> {
        self.unload(purpose).await;
        let folders = &self.core.ocr_machine().folders;
        folders.choose(purpose.fetchable(), chosen)?;
        self.core.background_queue().wake();
        Ok(())
    }

    async fn unload(&self, purpose: Purpose) {
        self.core
            .ocr_machine()
            .stop_fetching(purpose.fetchable());
        match purpose {
            Purpose::Meanings => self.core.meanings().unload().await,
            Purpose::Translation => self.core.translations().end().await,
            Purpose::Formulas => self.core.formulas().unload().await,
        }
    }
}

/// A repository as Hugging Face describes it.
struct Repository {
    name: String,
    revision: String,
    files: Vec<HubFile>,
    tags: Vec<String>,
    card: Value,
}

#[derive(Deserialize)]
struct HubFile {
    rfilename: String,
    #[serde(default)]
    size: u64,
    lfs: Option<LargeFile>,
}

#[derive(Deserialize)]
struct LargeFile {
    sha256: String,
}

impl From<&HubFile> for ChosenFile {
    fn from(file: &HubFile) -> ChosenFile {
        ChosenFile {
            path: file.rfilename.clone(),
            bytes: file.size,
            sha256: file.lfs.as_ref().map(|lfs| lfs.sha256.clone()),
        }
    }
}

const PATIENCE: Duration = Duration::from_secs(30);

/// What the page of a repository states of its model.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Page {
    pub license: Option<String>,
    /// `None` when the model has no other name than the repository.
    pub model: Option<String>,
}

/// A licence as it writes its own name, from the way Hugging Face writes it.
pub(super) fn license_name(id: &str) -> String {
    let creative = id.strip_prefix("cc-").and_then(|rest| rest.rsplit_once('-'));
    match (id, creative) {
        ("apache-2.0", _) => "Apache 2.0".to_owned(),
        ("mit", _) => "MIT".to_owned(),
        (_, Some((terms, version))) => format!("CC {} {version}", terms.to_uppercase()),
        _ => id.to_owned(),
    }
}

pub(super) async fn page_of(repository: &str) -> Result<Page, CoreError> {
    Repository::ask(repository).await?.page().await
}

/// What the page stated at one revision, which its owner cannot change any more.
pub(super) async fn page_at(repository: &str, revision: &str) -> Result<Page, CoreError> {
    Repository::ask_at(repository, Some(revision)).await?.page().await
}

impl Repository {
    async fn page(&self) -> Result<Page, CoreError> {
        Ok(Page {
            license: self.license(),
            model: match self.converted_from() {
                Some(model) => Some(model),
                None => self.named_by_paddle().await?,
            },
        })
    }

    async fn ask(name: &str) -> Result<Repository, CoreError> {
        Repository::ask_at(name, None).await
    }

    async fn ask_at(name: &str, revision: Option<&str>) -> Result<Repository, CoreError> {
        #[derive(Deserialize)]
        struct Described {
            id: String,
            sha: String,
            siblings: Vec<HubFile>,
            #[serde(default)]
            tags: Vec<String>,
            #[serde(default, rename = "cardData")]
            card: Value,
        }
        let name = name.trim().trim_start_matches(HUB).trim_matches('/');
        let mut parts = name.split('/');
        let is_part = |part: &str| {
            let is_letter = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
            !part.is_empty() && !part.starts_with('.') && part.chars().all(is_letter)
        };
        let (Some(owner), Some(own)) = (parts.next(), parts.next()) else {
            return Err(CoreError::UnknownRepository(name.to_owned()));
        };
        if !(is_part(owner) && is_part(own)) {
            return Err(CoreError::UnknownRepository(name.to_owned()));
        }
        let at = revision.map_or(String::new(), |revision| format!("/revision/{revision}"));
        let url = format!("{HUB}/api/models/{owner}/{own}{at}?blobs=true");
        let described: Described =
            serde_json::from_str(&text_of(&format!("{owner}/{own}"), &url).await?)?;
        Ok(Repository {
            name: described.id,
            revision: described.sha,
            files: described.siblings,
            tags: described.tags,
            card: described.card,
        })
    }

    /// A model and the files of its weights, which are named after it.
    fn parts(&self, graph: &str) -> Vec<ChosenFile> {
        let weights = [format!("{graph}_data"), format!("{graph}.data")];
        let model = self.files.iter().filter(|file| file.rfilename == graph);
        let weights = self
            .files
            .iter()
            .filter(|file| weights.iter().any(|name| file.rfilename.starts_with(name)));
        model.chain(weights).map(ChosenFile::from).collect()
    }

    /// The half that writes for one that sees, in the same folder and precision. The merged one
    /// keeps what it has read from step to step.
    fn writer_for(&self, seer: &str) -> Option<String> {
        let (folder, name) = seer.rsplit_once('/').unwrap_or(("", seer));
        let precision = name.strip_prefix("encoder_model")?;
        let writers = ["decoder_model_merged", "decoder_model"];
        let mut writers = writers.into_iter().map(|writer| match folder {
            "" => format!("{writer}{precision}"),
            _ => format!("{folder}/{writer}{precision}"),
        });
        writers.find(|writer| self.files.iter().any(|file| file.rfilename == *writer))
    }

    /// Windows takes others for a way to another folder.
    fn require_usual_names(&self, files: &[ChosenFile]) -> Result<(), CoreError> {
        match files.iter().any(|file| file.name().contains(['\\', ':'])) {
            true => Err(refused(format!("{} has files with unusual names", self.name))),
            false => Ok(()),
        }
    }

    /// The model this one is in another format or precision, and not one that was trained further.
    fn converted_from(&self) -> Option<String> {
        let mut tags = self.tags.iter();
        let model = tags.find_map(|tag| tag.strip_prefix("base_model:quantized:"))?;
        Some(model.rsplit('/').next()?.to_owned())
    }

    async fn named_by_paddle(&self) -> Result<Option<String>, CoreError> {
        let stated = self.paddle().await?;
        let name = stated.as_ref().and_then(|stated| stated["Global"]["model_name"].as_str());
        Ok(name.map(str::to_owned))
    }

    /// What PaddlePaddle writes beside its models, `None` in other repositories.
    async fn paddle(&self) -> Result<Option<Yaml>, CoreError> {
        const STATED: &str = "inference.yml";
        let Some(stated) = self.read(STATED).await? else {
            return Ok(None);
        };
        let stated = YamlLoader::load_from_str(&stated)
            .map_err(|e| refused(format!("{STATED} of {} cannot be read: {e}", self.name)))?;
        Ok(stated.into_iter().next())
    }

    /// What the classes of a model that reads lines stand for.
    async fn alphabet(&self) -> Result<String, CoreError> {
        let name = &self.name;
        let silent = || refused(format!("{name} does not state which letters it reads"));
        let stated = self.paddle().await?.ok_or_else(silent)?;
        let steps = stated["PreProcess"]["transform_ops"].as_vec();
        let heights = steps.into_iter().flatten().filter_map(|step| {
            let shape = &step["RecResizeImg"]["image_shape"];
            shape[1].as_i64()
        });
        if !heights.eq([LINE_HEIGHT as i64]) {
            return Err(refused(format!(
                "{name} does not read lines of {LINE_HEIGHT} pixels"
            )));
        }
        let letters = stated["PostProcess"]["character_dict"].as_vec();
        let letters = letters.ok_or_else(silent)?.iter().map(|letter| {
            let mut signs = letter.as_str()?.chars();
            Some(match (signs.next()?, signs.next()) {
                (letter, None) => letter,
                // Flags are written with two, and each class is one letter here.
                _ => char::REPLACEMENT_CHARACTER,
            })
        });
        letters.collect::<Option<String>>().ok_or_else(silent)
    }

    fn license(&self) -> Option<String> {
        Some(self.card.get("license")?.as_str()?.to_owned())
    }

    fn base_model(&self) -> Option<String> {
        let base = self.card.get("base_model")?;
        let base = base.as_array().map_or(Some(base), |all| all.first())?;
        Some(base.as_str()?.to_owned())
    }

    /// `None` when the repository has no such file.
    async fn read(&self, path: &str) -> Result<Option<String>, CoreError> {
        if !self.files.iter().any(|file| file.rfilename == path) {
            return Ok(None);
        }
        let url = address(&self.name, &self.revision, path);
        text_of(&self.name, &url).await.map(Some)
    }
}

/// What the repository of a model states, and where it is silent, the one it was made from.
struct Stated {
    own: Repository,
    base: Option<Repository>,
}

impl Stated {
    async fn read(&self, path: &str) -> Result<Option<String>, CoreError> {
        if let Some(text) = self.own.read(path).await? {
            return Ok(Some(text));
        }
        match &self.base {
            Some(base) => Ok(if_public(base.read(path).await)?.flatten()),
            None => Ok(None),
        }
    }

    async fn json<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>, CoreError> {
        let text = self.read(path).await?;
        Ok(text.map(|text| serde_json::from_str(&text)).transpose()?)
    }

    /// In the files of Sentence Transformers.
    async fn meanings(&self) -> Result<How, CoreError> {
        #[derive(Default, Deserialize)]
        struct Prompts {
            #[serde(default)]
            prompts: BTreeMap<String, String>,
        }
        let prompts: Prompts = self
            .json("config_sentence_transformers.json")
            .await?
            .unwrap_or_default();
        // The names it looks for, in this order.
        let prompt = |names: &[&str]| {
            let prompt = names.iter().find_map(|name| prompts.prompts.get(*name));
            prompt.cloned().unwrap_or_default()
        };
        Ok(How::Meanings {
            pooling: self.pooling().await?,
            question: prompt(&["query"]),
            answer: prompt(&["document", "passage", "corpus"]),
        })
    }

    async fn pooling(&self) -> Result<Option<Pooling>, CoreError> {
        #[derive(Deserialize)]
        struct Module {
            path: String,
            r#type: String,
        }
        let Some(modules) = self.json::<Vec<Module>>("modules.json").await? else {
            return Ok(None);
        };
        let kind = |module: &Module| {
            module
                .r#type
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_owned()
        };
        let known = ["Transformer", "Pooling", "Normalize"];
        if !modules
            .iter()
            .all(|module| known.contains(&kind(module).as_str()))
        {
            return Ok(None);
        }
        let Some(pooling) = modules.iter().find(|module| kind(module) == "Pooling") else {
            return Ok(None);
        };
        let config: Option<Value> = self.json(&format!("{}/config.json", pooling.path)).await?;
        let config = config.unwrap_or_default();
        let is_on = |key: &str| config.get(key).and_then(Value::as_bool).unwrap_or(false);
        if config.get("include_prompt").and_then(Value::as_bool) == Some(false) {
            return Ok(None);
        }
        let mode = config.get("pooling_mode").and_then(Value::as_str);
        let modes = [
            ("cls", "pooling_mode_cls_token", Pooling::First),
            ("lasttoken", "pooling_mode_lasttoken", Pooling::Last),
            ("mean", "pooling_mode_mean_tokens", Pooling::Mean),
        ];
        let mut modes = modes.into_iter();
        let stated = modes.find(|(name, key, _)| mode == Some(*name) || is_on(key));
        Ok(stated.map(|(.., pooling)| pooling))
    }

    /// In the files of Transformers.
    async fn formulas(&self, file: &str) -> Result<How, CoreError> {
        #[derive(Deserialize)]
        struct Size {
            width: u32,
            height: u32,
        }
        #[derive(Deserialize)]
        struct Steps {
            #[serde(default)]
            do_resize: bool,
            #[serde(default)]
            do_rescale: bool,
            #[serde(default)]
            do_normalize: bool,
            #[serde(default)]
            do_thumbnail: bool,
            #[serde(default)]
            do_pad: bool,
            #[serde(default)]
            do_center_crop: bool,
            #[serde(default)]
            do_align_long_axis: bool,
            size: Size,
            resample: u8,
            rescale_factor: f32,
            image_mean: Vec<f32>,
            image_std: Vec<f32>,
        }
        let name = &self.own.name;
        let silent = |what: &str| refused(format!("{name} does not state {what}"));
        let config: Value = self.json("config.json").await?.unwrap_or_default();
        if config.get("model_type").and_then(Value::as_str) != Some("vision-encoder-decoder") {
            return Err(refused(format!("{name} does not write what a picture shows")));
        }
        let steps = self.read("preprocessor_config.json").await?;
        let unprepared = || silent("how a picture is prepared for it, or in a way not known here");
        let steps: Steps = steps
            .and_then(|steps| serde_json::from_str(&steps).ok())
            .ok_or_else(unprepared)?;
        let is_known = steps.do_resize
            && steps.do_rescale
            && steps.do_normalize
            && steps.do_thumbnail == steps.do_pad
            && !steps.do_center_crop
            && !steps.do_align_long_axis
            && matches!(steps.resample, BILINEAR | BICUBIC)
            && steps.image_mean.len() == steps.image_std.len()
            && steps.size.width > 0
            && steps.size.height > 0;
        if !is_known {
            return Err(unprepared());
        }
        let decoder = config.get("decoder").cloned().unwrap_or_default();
        let generation: Option<Value> = self.json("generation_config.json").await?;
        // The library looks into the other two only when this file is not there.
        let places = match &generation {
            Some(generation) => vec![generation],
            None => vec![&config, &decoder],
        };
        let tokens = |key: &str| -> Option<Vec<u32>> {
            let token = |one: &Value| u32::try_from(one.as_u64()?).ok();
            places.iter().find_map(|place| match place.get(key)? {
                Value::Array(all) => all.iter().map(token).collect(),
                one => Some(vec![token(one)?]),
            })
        };
        let begin = tokens("decoder_start_token_id").or_else(|| tokens("bos_token_id"));
        let begin = begin.and_then(|begin| begin.first().copied());
        let longest = decoder.get("max_position_embeddings").and_then(Value::as_u64);
        let longest = longest.and_then(|longest| usize::try_from(longest).ok());
        let writer = self.own.writer_for(file).unwrap_or_default();
        Ok(How::Formulas {
            writer: writer.rsplit('/').next().unwrap_or_default().to_owned(),
            manner: Manner {
                width: steps.size.width,
                height: steps.size.height,
                is_fitted: steps.do_pad,
                is_cubic: steps.resample == BICUBIC,
                factor: steps.rescale_factor,
                mean: steps.image_mean,
                spread: steps.image_std,
                begin: begin.ok_or_else(|| silent("what begins an answer"))?,
                ends: tokens("eos_token_id").ok_or_else(|| silent("what ends an answer"))?,
                longest: longest.ok_or_else(|| silent("how long an answer can be"))?,
            },
        })
    }

    async fn translation(&self, file: &str) -> Result<How, CoreError> {
        let name = &self.own.name;
        let config: Value = self
            .json("tokenizer_config.json")
            .await?
            .unwrap_or_default();
        let template = match self.read("chat_template.jinja").await? {
            Some(template) => Some(template),
            None => in_config(&config),
        };
        let Some(template) = template else {
            return Err(refused(format!(
                "{name} does not state how it is asked, it has no chat template"
            )));
        };
        let Around {
            before,
            after,
            only_translates,
        } = around_question(&template, &config)
            .map_err(|e| refused(format!("the chat template of {name} cannot be used: {e:#}")))?;
        // What ONNX Runtime GenAI writes beside the models it converts.
        let converted: Value = self.json(CONVERTED).await?.unwrap_or_default();
        let converted = converted.get("model").cloned().unwrap_or_default();
        let is_given = |input: &str| {
            converted
                .pointer(&format!("/decoder/inputs/{input}"))
                .is_some()
        };
        let takes_vectors = is_given("inputs_embeds") && !is_given("input_ids");
        if takes_vectors {
            let kind = converted.get("type").and_then(Value::as_str);
            let is_tied = kind.is_some_and(|kind| TIED.contains(&kind));
            // Looked at before the weights are fetched, which are thousands of times as large.
            let url = address(name, &self.own.revision, file);
            let model = answer_of(name, &url).await?.bytes().await;
            let model = model.map_err(|e| CoreError::Network(format!("Hugging Face: {e}")))?;
            if !is_tied || Head::of(&model).is_err() {
                return Err(refused(format!(
                    "the model of {name} takes the vectors of the tokens, and the repository lacks them"
                )));
            }
        }
        let kept_length = converted.pointer("/decoder/head_size");
        let kept_length = kept_length.and_then(Value::as_u64);
        let mut ends = Vec::new();
        for file in ["generation_config.json", "config.json", CONVERTED] {
            let config: Value = match file {
                CONVERTED => converted.clone(),
                _ => self.json(file).await?.unwrap_or_default(),
            };
            ends = match config.get("eos_token_id") {
                Some(Value::Array(all)) => all.iter().filter_map(Value::as_u64).collect(),
                Some(one) => one.as_u64().into_iter().collect(),
                None => Vec::new(),
            };
            if !ends.is_empty() {
                break;
            }
        }
        if ends.is_empty() {
            return Err(refused(format!(
                "{name} does not state what ends an answer"
            )));
        }
        let ends = ends
            .into_iter()
            .filter_map(|end| u32::try_from(end).ok())
            .collect();
        Ok(How::Translation {
            before,
            after,
            ends,
            only_translates,
            takes_vectors,
            kept_length: kept_length.and_then(|length| usize::try_from(length).ok()),
        })
    }
}

/// As Pillow numbers the ways to resize.
const BILINEAR: u8 = 2;
const BICUBIC: u8 = 3;
const CONVERTED: &str = "genai_config.json";

fn in_config(config: &Value) -> Option<String> {
    match config.get("chat_template")? {
        Value::String(template) => Some(template.clone()),
        Value::Array(named) => {
            let is_default =
                |one: &&Value| one.get("name").and_then(Value::as_str) == Some("default");
            let template = named.iter().find(is_default)?.get("template")?;
            Some(template.as_str()?.to_owned())
        }
        _ => None,
    }
}

struct Around {
    before: String,
    after: String,
    only_translates: bool,
}

/// What a chat template puts before and after a question of the user.
fn around_question(template: &str, config: &Value) -> Result<Around, minijinja::Error> {
    const QUESTION: &str = "UNDERSCORE-QUESTION";
    let special = |name: &str| {
        let token = config.get(name)?;
        let token = token.get("content").unwrap_or(token);
        Some(token.as_str()?.to_owned())
    };
    let mut environment = Environment::new();
    // As the library that the templates are written for reads them.
    let syntax = SyntaxConfig::builder()
        .trim_blocks(true)
        .lstrip_blocks(true)
        .build()?;
    environment.set_syntax(syntax);
    environment.set_unknown_method_callback(minijinja_contrib::pycompat::unknown_method_callback);
    environment.add_function("raise_exception", |reason: String| -> Result<String, _> {
        Err(minijinja::Error::new(ErrorKind::InvalidOperation, reason))
    });
    let around = |content: minijinja::Value, only_translates: bool| {
        let asked = environment.render_str(
            template,
            context! {
                messages => [context! { role => "user", content => content }],
                add_generation_prompt => true,
                enable_thinking => false,
                bos_token => special("bos_token"),
                eos_token => special("eos_token"),
            },
        )?;
        let Some((before, after)) = asked.split_once(QUESTION) else {
            let left_out = "it leaves the question out";
            return Err(minijinja::Error::new(ErrorKind::InvalidOperation, left_out));
        };
        Ok(Around {
            before: before.to_owned(),
            after: after.to_owned(),
            only_translates,
        })
    };
    around(QUESTION.into(), false).or_else(|error| {
        // As TranslateGemma is asked, which refuses anything else.
        let text = context! {
            type => "text",
            source_lang_code => "en",
            target_lang_code => "ko",
            text => QUESTION,
        };
        around(vec![text].into(), true).map_err(|_| error)
    })
}

pub(super) fn address(repository: &str, revision: &str, path: &str) -> String {
    const ESCAPED: AsciiSet = CONTROLS.add(b' ').add(b'#').add(b'?').add(b'%');
    let path = utf8_percent_encode(path, &ESCAPED);
    format!("{HUB}/{repository}/resolve/{revision}/{path}")
}

async fn text_of(repository: &str, url: &str) -> Result<String, CoreError> {
    let text = answer_of(repository, url).await?.text().await;
    text.map_err(|e| CoreError::Network(format!("Hugging Face: {e}")))
}

async fn answer_of(repository: &str, url: &str) -> Result<reqwest::Response, CoreError> {
    let unreachable = |e: reqwest::Error| CoreError::Network(format!("Hugging Face: {e}"));
    let client = reqwest::Client::builder()
        .timeout(PATIENCE)
        .build()
        .map_err(unreachable)?;
    let answer = client.get(url).send().await.map_err(unreachable)?;
    // It says 401 of a repository that does not exist.
    if matches!(answer.status().as_u16(), 401 | 403 | 404) {
        return Err(CoreError::UnknownRepository(repository.to_owned()));
    }
    answer.error_for_status().map_err(unreachable)
}

/// The licence of some models has to be agreed to before their files can be read.
fn if_public<T>(asked: Result<T, CoreError>) -> Result<Option<T>, CoreError> {
    match asked {
        Ok(found) => Ok(Some(found)),
        Err(CoreError::UnknownRepository(_)) => Ok(None),
        Err(e) => Err(e),
    }
}

fn refused(reason: String) -> CoreError {
    CoreError::IncompleteModel(reason)
}

/// Fails when a model needs something that nobody gives it.
pub(super) fn require_known(names: &[&str], known: impl Fn(&str) -> bool) -> Result<(), CoreError> {
    match names.iter().find(|name| !known(name)) {
        Some(name) => Err(failed(format!(
            "the model needs {name}, which is not known here"
        ))),
        None => Ok(()),
    }
}
