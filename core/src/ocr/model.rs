//! The models that recognise print, where their files are and how they come onto the machine.

use super::chosen::{address, Chosen, How};
use super::{ModelState, Presence};
use crate::error::{io_at, CoreError};
use crate::util::hex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OcrModel {
    /// Comes with the app.
    Tiny,
    Small,
    /// Korean and English. Tiny and small know no Hangul.
    Korean,
    /// One of the user's choice from Hugging Face.
    #[serde(rename = "own_scans")]
    Own,
}

pub(super) struct ModelFile {
    name: &'static str,
    /// The repository on Hugging Face, the revision, and the file there.
    source: (&'static str, &'static str, &'static str),
    sha256: &'static str,
    bytes: u64,
}

const TINY_LINES: ModelFile = ModelFile {
    name: "tiny-lines.onnx",
    source: (
        "PaddlePaddle/PP-OCRv6_tiny_det_onnx",
        "2ba1506c0380b8f0b03dd142459aac66d4421f6c",
        "inference.onnx",
    ),
    sha256: "193bab7a04fca699a6c82e6abb5b81bdb28177f0abd4062552b04908dafb19f8",
    bytes: 1_780_590,
};
const TINY_LETTERS: ModelFile = ModelFile {
    name: "tiny-letters.onnx",
    source: (
        "PaddlePaddle/PP-OCRv6_tiny_rec_onnx",
        "2612ab37152ae0a677521bae4e1e3d4fb4cf7c30",
        "inference.onnx",
    ),
    sha256: "9ef676d6ed3c88256a2d92c640c44f25b0c40947e111b14b8be8f594091563e6",
    bytes: 4_462_639,
};
const SMALL_LINES: ModelFile = ModelFile {
    name: "small-lines.onnx",
    source: (
        "PaddlePaddle/PP-OCRv6_small_det_onnx",
        "28fe5895c24fd108c19eb3e8479f4ab385fbfc62",
        "inference.onnx",
    ),
    sha256: "d73e0058b7a8086bbd57f3d10b8bcd4ff95363f67e06e2762b5e814fe9c9410e",
    bytes: 9_880_512,
};
const SMALL_LETTERS: ModelFile = ModelFile {
    name: "small-letters.onnx",
    source: (
        "PaddlePaddle/PP-OCRv6_small_rec_onnx",
        "b8f84f0b80c529de40b4fbb3544b84fa7233a513",
        "inference.onnx",
    ),
    sha256: "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634",
    bytes: 21_159_378,
};
const KOREAN_LETTERS: ModelFile = ModelFile {
    name: "korean-letters.onnx",
    source: (
        "PaddlePaddle/korean_PP-OCRv5_mobile_rec_onnx",
        "5c6f574b8e2230adf4287b33e736d71b9fabd28e",
        "inference.onnx",
    ),
    sha256: "92f0b7785e64fc9090106a241cf4c1eb97472824558272751b88a2a4476d3a08",
    bytes: 13_418_787,
};

pub(super) const FORMULA_PLACES: ModelFile = ModelFile {
    name: "formula-places.onnx",
    source: (
        "PaddlePaddle/PP-DocLayoutV4_onnx",
        "beb3488e0d7f3a3610d5dc9c2277de8fbdf40d1c",
        "inference.onnx",
    ),
    sha256: "47e158c877ba082674a00463e01a52aa84917f3ba5a2c77731688c85eb4b6e75",
    bytes: 136_832_715,
};
// For non-commercial use only, CC BY-NC-SA 4.0. So nothing of it may come with the app.
pub(super) const FORMULA_PICTURE: ModelFile = ModelFile {
    name: "formula-encoder.onnx",
    source: (
        "wei2hu0/screen2tex-student-104m",
        "3319cbf24023f005d076999c6cc39e9e6ab71a3a",
        "encoder.int8.onnx",
    ),
    sha256: "171d2c05206d54c70c47294932f1c15b8adfaa053d176f4f2701a43e1805dfe2",
    bytes: 117_564_211,
};
pub(super) const FORMULA_TEXT: ModelFile = ModelFile {
    name: "formula-decoder.onnx",
    source: (
        "wei2hu0/screen2tex-student-104m",
        "3319cbf24023f005d076999c6cc39e9e6ab71a3a",
        "decoder_mtp.int8.onnx",
    ),
    sha256: "fc5e230ece387f1dda77318e16976d162addfdedb7c985b67a4dbe07b23e501b",
    bytes: 53_182_770,
};
pub(super) const FORMULA_TOKENS: ModelFile = ModelFile {
    name: "formula-tokens.json",
    source: (
        "wei2hu0/screen2tex-student-104m",
        "3319cbf24023f005d076999c6cc39e9e6ab71a3a",
        "vocab.json",
    ),
    sha256: "73dc7da16695f2f4d959ef5cb7e684946af61af6f3c65613e191144775d77cbe",
    bytes: 28_737,
};

pub(super) const MEANING: ModelFile = ModelFile {
    name: "meaning.onnx",
    source: (
        "onnx-community/embeddinggemma-2-ONNX",
        "daa72c51243991dfcaf9f9137d2c573d8f7790c0",
        "onnx/model_q4.onnx",
    ),
    sha256: "f9eeba97acddf139b8ee2ddf04bc30dceafa88de93fadf74d7644e0d61a477a9",
    bytes: 490_742,
};
// The model names this file.
pub(super) const MEANING_WEIGHTS: ModelFile = ModelFile {
    name: "model_q4.onnx_data",
    source: (
        "onnx-community/embeddinggemma-2-ONNX",
        "daa72c51243991dfcaf9f9137d2c573d8f7790c0",
        "onnx/model_q4.onnx_data",
    ),
    sha256: "c3975f2d1ab7a1878ae31a7d7a9b7804a827aff3800b60dfceafce21cac3df49",
    bytes: 174_028_800,
};
pub(super) const MEANING_TOKENS: ModelFile = ModelFile {
    name: "meaning-tokens.json",
    source: (
        "onnx-community/embeddinggemma-2-ONNX",
        "daa72c51243991dfcaf9f9137d2c573d8f7790c0",
        "tokenizer.json",
    ),
    sha256: "4d777ef5bdc1aa36227abdfb77c3e49e7b9c892d16e1b6bda41c393504828be4",
    bytes: 32_170_510,
};

pub(super) const TRANSLATION: ModelFile = ModelFile {
    name: "translation.onnx",
    source: (
        "konstbet/Hy-MT3-1.8B-ONNX",
        "bbd5b9b1774028a4da4a780fffc3826b069f8227",
        "onnx/model_q4f16.onnx",
    ),
    sha256: "21c86744d3f58570df6447b83fa2f9954e376d518832a57654adfca5947ccb5f",
    bytes: 369_231,
};
// The model names this file.
pub(super) const TRANSLATION_WEIGHTS: ModelFile = ModelFile {
    name: "model_q4f16.onnx_data",
    source: (
        "konstbet/Hy-MT3-1.8B-ONNX",
        "bbd5b9b1774028a4da4a780fffc3826b069f8227",
        "onnx/model_q4f16.onnx_data",
    ),
    sha256: "0d8ad84eb99cb277de265b90e0a575c5fddb34b81ab6988826b61cd56115b126",
    bytes: 1_074_841_600,
};
pub(super) const TRANSLATION_TOKENS: ModelFile = ModelFile {
    name: "translation-tokens.json",
    source: (
        "konstbet/Hy-MT3-1.8B-ONNX",
        "bbd5b9b1774028a4da4a780fffc3826b069f8227",
        "tokenizer.json",
    ),
    sha256: "b475bbef1b0b2fd57dcb865332b546475bd1ede2deb3bb91bafd0c047a8a530a",
    bytes: 9_527_287,
};

/// What can be fetched onto the machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Fetchable {
    Print(OcrModel),
    /// What finds the formulas of a page and reads them.
    Formulas,
    /// Of these, what finds them, for when a service reads them.
    Places,
    /// What compares passages with a question.
    Meanings,
    /// What translates English into Korean.
    Translation,
}

/// Something to be fetched, and what it is called here.
struct Wanted {
    name: String,
    url: String,
    sha256: Option<String>,
    bytes: u64,
}

impl From<&&ModelFile> for Wanted {
    fn from(file: &&ModelFile) -> Wanted {
        let (repository, revision, path) = file.source;
        Wanted {
            name: file.name.to_owned(),
            url: address(repository, revision, path),
            sha256: Some(file.sha256.to_owned()),
            bytes: file.bytes,
        }
    }
}

impl ModelFile {
    /// On Hugging Face.
    pub fn repository(&self) -> &'static str {
        self.source.0
    }

    pub fn revision(&self) -> &'static str {
        self.source.1
    }

    /// The name of a model, another one for each version of it.
    pub fn id(&self) -> String {
        let (repository, revision, path) = self.source;
        format!("{repository}@{revision}/{path}")
    }
}

impl Fetchable {
    const ALL: [Fetchable; 5] = [
        Fetchable::Print(OcrModel::Small),
        Fetchable::Print(OcrModel::Korean),
        Fetchable::Formulas,
        Fetchable::Meanings,
        Fetchable::Translation,
    ];

    pub fn named(name: &str) -> Result<Fetchable, CoreError> {
        let mut all = Fetchable::ALL.into_iter();
        all.find(|model| model.name() == name).ok_or_else(|| {
            let names = Fetchable::ALL.map(Fetchable::name).join(", ");
            CoreError::InvalidInput(format!("there is no model {name}, only {names}"))
        })
    }

    /// Of all that is fetched for the one the app was made with.
    pub fn offered_bytes(self) -> u64 {
        self.fetched().iter().map(|file| file.bytes).sum()
    }

    fn fetched(self) -> &'static [&'static ModelFile] {
        match self {
            Fetchable::Print(OcrModel::Tiny | OcrModel::Own) => &[],
            Fetchable::Print(OcrModel::Small) => &[&SMALL_LINES, &SMALL_LETTERS],
            Fetchable::Print(OcrModel::Korean) => &[&KOREAN_LETTERS],
            Fetchable::Formulas => &[
                &FORMULA_PLACES,
                &FORMULA_PICTURE,
                &FORMULA_TEXT,
                &FORMULA_TOKENS,
            ],
            Fetchable::Places => &[&FORMULA_PLACES],
            Fetchable::Meanings => &[&MEANING, &MEANING_WEIGHTS, &MEANING_TOKENS],
            Fetchable::Translation => &[&TRANSLATION, &TRANSLATION_WEIGHTS, &TRANSLATION_TOKENS],
        }
    }

    /// All files it needs, also those that come with the app.
    fn files(self) -> Vec<&'static ModelFile> {
        match self {
            Fetchable::Print(model) => {
                let letters = model.letters().map(|(file, _)| file);
                [model.lines()].into_iter().chain(letters).collect()
            }
            _ => self.fetched().to_vec(),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Fetchable::Print(model) => model.as_str(),
            Fetchable::Formulas => "formulas",
            Fetchable::Places => "places",
            Fetchable::Meanings => "meanings",
            Fetchable::Translation => "translation",
        }
    }
}

impl OcrModel {
    /// Those the app was made with.
    pub const ALL: [OcrModel; 3] = [OcrModel::Tiny, OcrModel::Small, OcrModel::Korean];

    pub fn as_str(self) -> &'static str {
        match self {
            OcrModel::Tiny => "tiny",
            OcrModel::Small => "small",
            OcrModel::Korean => "korean",
            OcrModel::Own => "own_scans",
        }
    }

    pub(super) fn lines(self) -> &'static ModelFile {
        match self {
            OcrModel::Tiny | OcrModel::Korean | OcrModel::Own => &TINY_LINES,
            OcrModel::Small => &SMALL_LINES,
        }
    }

    /// The model of the letters, and what its classes stand for, from the second on. The first is no
    /// letter, the one after these is a space. `None` for the one of the user's choice.
    pub(super) fn letters(self) -> Option<(&'static ModelFile, &'static str)> {
        match self {
            OcrModel::Tiny => Some((&TINY_LETTERS, include_str!("../../assets/ocr/tiny.txt"))),
            OcrModel::Small => Some((&SMALL_LETTERS, include_str!("../../assets/ocr/small.txt"))),
            OcrModel::Korean => {
                Some((&KOREAN_LETTERS, include_str!("../../assets/ocr/korean.txt")))
            }
            OcrModel::Own => None,
        }
    }

    /// Whether its letters are compared with what is usual in papers. The table of that is of
    /// English ones, and one of the user's choice may read any language.
    pub(super) fn is_corrected(self) -> bool {
        matches!(self, OcrModel::Tiny | OcrModel::Small)
    }
}

const DIR_ENV: &str = "UNDERSCORE_OCR_DIR";
const FETCHED_DIR: &str = "ocr";
pub(super) const HUB: &str = "https://huggingface.co";

/// The folder of what comes with the app, and the one of what was fetched.
#[derive(Clone)]
pub(super) struct Folders {
    shipped: Option<PathBuf>,
    fetched: PathBuf,
    /// Whether the user's own model is taken for this one, whatever is chosen.
    taken: Option<(Fetchable, bool)>,
}

impl Folders {
    pub fn new(shipped: Option<PathBuf>, app_config_dir: &Path) -> Folders {
        let named = std::env::var_os(DIR_ENV).map(PathBuf::from);
        Folders {
            shipped: named.or(shipped),
            fetched: app_config_dir.join(FETCHED_DIR),
            taken: None,
        }
    }

    /// As if the user had chosen their own model, or that of the app.
    pub fn taking(&self, model: Fetchable, is_own: bool) -> Folders {
        Folders {
            taken: Some((model, is_own)),
            ..self.clone()
        }
    }

    pub fn shipped(&self, name: &str) -> Result<PathBuf, CoreError> {
        let path = self.shipped.as_ref().map(|dir| dir.join(name));
        path.filter(|path| path.is_file())
            .ok_or_else(|| CoreError::Ocr(format!("{name} is not beside the app")))
    }

    /// What the models were translated to for the GPUs of this machine.
    pub fn shaders(&self) -> PathBuf {
        self.fetched.join("shaders")
    }

    pub fn find(&self, file: &ModelFile) -> Result<PathBuf, CoreError> {
        match self.is_fetched(file.name, file.bytes) {
            true => Ok(self.fetched.join(file.name)),
            false => self.shipped(file.name),
        }
    }

    /// As [`OcrModel::letters`], also for the one of the user's choice.
    pub fn letters(&self, model: OcrModel) -> Result<(PathBuf, String), CoreError> {
        if let Some((file, alphabet)) = model.letters() {
            return Ok((self.find(file)?, alphabet.to_owned()));
        }
        let own = Fetchable::Print(model);
        match self.chosen(own)? {
            Some(chosen) => match (&chosen.how, self.files_of(own, &chosen).pop()) {
                (How::Scans { alphabet }, Some(file)) => Ok((file, alphabet.clone())),
                _ => Err(CoreError::Ocr(format!("{} reads no lines", chosen.id()))),
            },
            None => Err(CoreError::Ocr("no model was chosen".into())),
        }
    }

    /// All files of a model, also those that come with the app.
    pub fn size(&self, model: Fetchable) -> u64 {
        let of_app = model.files().into_iter();
        let fetched = model.fetched().iter().map(|file| file.bytes).sum::<u64>();
        of_app.map(|file| file.bytes).sum::<u64>() - fetched + self.bytes(model)
    }

    /// A file of another length is from a model that was in use before under the same name.
    fn is_fetched(&self, name: &str, bytes: u64) -> bool {
        let found = std::fs::metadata(self.fetched.join(name));
        found.is_ok_and(|found| found.is_file() && found.len() == bytes)
    }

    fn choice_file(&self, model: Fetchable) -> PathBuf {
        self.fetched.join(format!("{}.json", model.name()))
    }

    /// The model of the user's choice, `None` for the one the app was made with.
    pub fn chosen(&self, model: Fetchable) -> Result<Option<Chosen>, CoreError> {
        let chosen = self.kept_choice(model)?;
        let taken = self.taken.filter(|(taken, _)| *taken == model);
        Ok(chosen.filter(|chosen| taken.map_or(!chosen.is_set_aside, |(_, is_own)| is_own)))
    }

    /// Also one that is not used now.
    pub fn kept_choice(&self, model: Fetchable) -> Result<Option<Chosen>, CoreError> {
        let path = self.choice_file(model);
        match std::fs::read(&path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io_at(&path, e)),
        }
    }

    /// Takes the files of the choice before off this machine.
    pub fn choose(&self, model: Fetchable, chosen: Option<&Chosen>) -> Result<(), CoreError> {
        let before = self.kept_choice(model)?;
        if before.as_ref() == chosen {
            return Ok(());
        }
        if let Some(before) = before {
            let is_same = chosen.is_some_and(|chosen| chosen.id() == before.id());
            if !is_same {
                let is_needed = chosen.is_some() || self.find(&FORMULA_TEXT).is_ok();
                self.remove_files(model, Some(&before), is_needed)?;
            }
        }
        self.write_choice(model, chosen)
    }

    fn write_choice(&self, model: Fetchable, chosen: Option<&Chosen>) -> Result<(), CoreError> {
        let bytes = serde_json::to_vec_pretty(&chosen)?;
        crate::papers::fs::atomic_write(&self.choice_file(model), &bytes)
    }

    /// Leaves the files where they are.
    pub fn set_aside(&self, model: Fetchable, is_set_aside: bool) -> Result<(), CoreError> {
        let Some(chosen) = self.kept_choice(model)? else {
            return Ok(());
        };
        let chosen = Chosen {
            is_set_aside,
            ..chosen
        };
        self.write_choice(model, Some(&chosen))
    }

    /// The files of a model of the user's choice, in the order it names them.
    pub fn files_of(&self, model: Fetchable, chosen: &Chosen) -> Vec<PathBuf> {
        let dir = self.fetched.join(model.name());
        chosen
            .files
            .iter()
            .map(|file| dir.join(file.name()))
            .collect()
    }

    fn wanted(&self, model: Fetchable) -> Vec<Wanted> {
        // A choice that cannot be read is told of when the model is opened.
        self.wanted_of(model, self.chosen(model).ok().flatten().as_ref())
    }

    fn wanted_of(&self, model: Fetchable, chosen: Option<&Chosen>) -> Vec<Wanted> {
        let Some(chosen) = chosen else {
            return model.fetched().iter().map(Wanted::from).collect();
        };
        let wanted = |file: &super::chosen::ChosenFile| Wanted {
            name: format!("{}/{}", model.name(), file.name()),
            url: address(&chosen.repository, &chosen.revision, &file.path),
            sha256: file.sha256.clone(),
            bytes: file.bytes,
        };
        // What finds the formulas is the same for every model that reads them.
        let places = (model == Fetchable::Formulas).then(|| Wanted::from(&&FORMULA_PLACES));
        places.into_iter().chain(chosen.files.iter().map(wanted)).collect()
    }

    /// How much has to be fetched for a model.
    pub fn bytes(&self, model: Fetchable) -> u64 {
        self.wanted(model).iter().map(|file| file.bytes).sum()
    }

    pub fn has(&self, model: Fetchable) -> bool {
        match self.chosen(model) {
            Ok(None) if model == Fetchable::Print(OcrModel::Own) => false,
            Ok(None) => model.files().iter().all(|file| self.find(file).is_ok()),
            _ => self.bytes_here(model) == self.bytes(model),
        }
    }

    pub fn bytes_here(&self, model: Fetchable) -> u64 {
        self.here_of(&self.wanted(model))
    }

    fn here_of(&self, wanted: &[Wanted]) -> u64 {
        let here = wanted
            .iter()
            .filter(|file| self.is_fetched(&file.name, file.bytes));
        here.map(|file| file.bytes).sum()
    }

    /// Of a model that is not used now, so it is not fetched either.
    pub fn presence_of(&self, model: Fetchable, chosen: Option<&Chosen>) -> Presence {
        let wanted = self.wanted_of(model, chosen);
        let bytes = wanted.iter().map(|file| file.bytes).sum();
        let bytes_here = self.here_of(&wanted);
        let state = match bytes_here == bytes {
            true => ModelState::Ready,
            false => ModelState::Missing,
        };
        Presence {
            state,
            bytes_here,
            bytes,
        }
    }

    pub fn remove(&self, model: Fetchable) -> Result<(), CoreError> {
        self.remove_of(model, self.chosen(model)?.as_ref())
    }

    /// Of the user's choice, or without one that of the app.
    pub fn remove_of(&self, model: Fetchable, chosen: Option<&Chosen>) -> Result<(), CoreError> {
        let is_needed = match chosen {
            Some(_) => self.find(&FORMULA_TEXT).is_ok(),
            None => self.kept_choice(model)?.is_some(),
        };
        self.remove_files(model, chosen, is_needed)
    }

    /// Without what finds the formulas when another model still needs it.
    fn remove_files(
        &self,
        model: Fetchable,
        chosen: Option<&Chosen>,
        is_needed: bool,
    ) -> Result<(), CoreError> {
        let wanted = self.wanted_of(model, chosen).into_iter();
        for file in wanted.filter(|file| !is_needed || file.name != FORMULA_PLACES.name) {
            let path = self.fetched.join(file.name);
            if path.is_file() {
                std::fs::remove_file(&path).map_err(|e| io_at(&path, e))?;
            }
        }
        Ok(())
    }

    /// Fetches what a model still lacks, and says after each piece how many bytes of it are here.
    pub async fn fetch(&self, model: Fetchable, here: impl Fn(u64)) -> Result<(), CoreError> {
        let mut done = 0;
        for file in self.wanted(model) {
            let path = self.fetched.join(&file.name);
            if !self.is_fetched(&file.name, file.bytes) {
                let dir = path.parent().unwrap_or(&self.fetched);
                std::fs::create_dir_all(dir).map_err(|e| io_at(dir, e))?;
                self.fetch_file(&file, &path, |bytes| here(done + bytes))
                    .await?;
            }
            done += file.bytes;
            here(done);
        }
        Ok(())
    }

    async fn fetch_file(
        &self,
        file: &Wanted,
        path: &Path,
        here: impl Fn(u64),
    ) -> Result<(), CoreError> {
        let unreachable =
            |e: reqwest::Error| CoreError::Network(format!("{} did not arrive: {e}", file.name));
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(15))
            .read_timeout(Duration::from_secs(30))
            .build()
            .map_err(unreachable)?;
        let answer = client.get(&file.url).send().await.map_err(unreachable)?;
        let mut answer = answer.error_for_status().map_err(unreachable)?;
        let part = crate::papers::fs::part_path(path);
        let mut out = std::fs::File::create(&part).map_err(|e| io_at(&part, e))?;
        let (mut digest, mut bytes) = (Sha256::new(), 0);
        while let Some(piece) = answer.chunk().await.map_err(unreachable)? {
            digest.update(&piece);
            out.write_all(&piece).map_err(|e| io_at(&part, e))?;
            bytes += piece.len() as u64;
            here(bytes);
        }
        out.sync_all().map_err(|e| io_at(&part, e))?;
        drop(out);
        let is_whole = bytes == file.bytes;
        let digest = hex(&digest.finalize());
        if !is_whole
            || file
                .sha256
                .as_ref()
                .is_some_and(|expected| *expected != digest)
        {
            let _ = std::fs::remove_file(&part);
            return Err(CoreError::Network(format!("{} arrived damaged", file.name)));
        }
        std::fs::rename(&part, path).map_err(|e| io_at(path, e))
    }
}
