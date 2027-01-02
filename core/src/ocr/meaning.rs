//! Finds passages of the papers by what they mean.

use super::about::Timed;
use super::behind;
use super::chosen::{require_known, How, Pooling, Purpose};
use super::engine::{environment, failed, nothing_kept, numbers_of, open, Threads, PAST};
use super::model::{Fetchable, Folders, MEANING, MEANING_TOKENS, MEANING_WEIGHTS};
use super::pieces::Pieces;
use super::speed::{First, Run, Sample};
use super::{ModelKind, ModelState, Presence};
use crate::apis::Task;
use crate::error::CoreError;
use crate::facade::Core;
use crate::geometry::Bounds;
use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;
use serde::Serialize;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use tokenizers::{EncodeOptions, Tokenizer};

/// About the most tokens of a passage. A PDF does not tell where a paragraph ends, so passages are
/// whole lines without regard to it.
const PASSAGE: usize = 128;
/// The same in words, for a service that does not tell its tokens.
const PASSAGE_IN_WORDS: usize = 96;
/// How the model was taught to tell a question from what may answer it.
const QUESTION: &str = "task: search result | query: ";
const ANSWER: &str = "title: none | text: ";

pub(super) struct Loaded {
    reader: Reader,
}

/// The model while it is in memory. Those who wait are served in the order they came.
pub(super) type Kept = Arc<tokio::sync::Mutex<Option<Loaded>>>;

/// Printed lines of a page that belong to a passage, as [`crate::find`] keeps them.
type Lines = (usize, usize);

/// A passage that may answer a question.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Passage {
    pub paper_key: String,
    pub title: Option<String>,
    pub page: i32,
    pub text: String,
    /// The boxes of its lines, in points.
    pub bounds: Vec<Bounds>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Answers {
    /// The closest to the question first.
    pub passages: Vec<Passage>,
    /// How many papers were not looked through, or not whole, as not all of their pages are read
    /// for this yet.
    pub unread: usize,
}

/// Where a question is asked.
#[derive(Debug, Clone, Copy)]
pub enum Among<'a> {
    Paper(&'a str),
    /// The papers that the user has made a project of.
    Projects,
    /// Also those that were opened from the references of another.
    AllHeld,
}

pub struct Meanings<'a> {
    core: &'a Core,
}

impl Core {
    pub fn meanings(&self) -> Meanings<'_> {
        Meanings { core: self }
    }
}

impl Meanings<'_> {
    pub fn presence(&self) -> Presence {
        self.core.ocr_machine().presence(Fetchable::Meanings)
    }

    /// Brings the model onto this machine and returns when it is here, or when
    /// [`Self::stop_fetching`] ended it.
    pub async fn fetch(&self) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        machine.fetch(Fetchable::Meanings).await?;
        if machine.folders.has(Fetchable::Meanings) {
            self.try_choice().await?;
        }
        self.core.background_queue().wake();
        Ok(())
    }

    pub fn stop_fetching(&self) {
        self.core.ocr_machine().stop_fetching(Fetchable::Meanings);
    }

    /// Goes back to the model the app was made with when the one of the user's choice does not work.
    async fn try_choice(&self) -> Result<(), CoreError> {
        if self
            .core
            .model_choices()
            .chosen(Purpose::Meanings)?
            .is_none()
        {
            return Ok(());
        }
        let tried = self
            .with_model(|reader| reader.vector(&reader.question("a")))
            .await;
        if tried.is_err() {
            self.core
                .model_choices()
                .unchoose(Purpose::Meanings)
                .await?;
        }
        tried
            .map(|_| ())
            .map_err(|e| CoreError::UnusableModel(e.to_string()))
    }

    pub(super) async fn unload(&self) {
        *self.core.ocr_machine().meanings.lock().await = None;
    }

    /// The name of the model whose vectors count.
    async fn model(&self) -> Result<String, CoreError> {
        match self.core.apis().used(Task::Meanings).await? {
            Some(api) => Ok(api.model_name()),
            None => self.model_here(),
        }
    }

    /// The name of the model whose vectors count, `None` when it cannot be asked now.
    pub(crate) async fn reader(&self) -> Option<String> {
        match self.core.asked(Task::Meanings).await {
            Ok(Some(service)) => Some(service.name),
            Ok(None) if self.presence().state == ModelState::Ready => self.model_here().ok(),
            _ => None,
        }
    }

    /// Whether [`Self::ask`] has a model to ask.
    pub async fn can_ask(&self) -> bool {
        self.reader().await.is_some()
    }

    /// How many numbers a vector of a model has, `None` when it has read nothing.
    pub(crate) async fn length_of(&self, model: &str) -> Result<Option<i64>, CoreError> {
        let length = sqlx::query_scalar(
            "SELECT length(vectors) / json_array_length(passages) FROM meanings \
             WHERE model = ? AND passages <> '[]' LIMIT 1",
        );
        let length = length.bind(model);
        Ok(length
            .fetch_optional(self.core.library()?.store.pool())
            .await?)
    }

    fn model_here(&self) -> Result<String, CoreError> {
        let folders = &self.core.ocr_machine().folders;
        let chosen = folders.chosen(Fetchable::Meanings)?;
        Ok(chosen.map_or_else(|| MEANING.id(), |chosen| chosen.id()))
    }

    /// Takes the model off this machine. What it has read stays.
    pub async fn remove(&self) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        let mut loaded = machine.meanings.lock().await;
        *loaded = None;
        machine.folders.remove(Fetchable::Meanings)
    }

    /// The pages of a held paper that were not read for this yet.
    pub(crate) async fn unread(&self, paper_key: &str) -> Result<Vec<i32>, CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        let read: Vec<i32> =
            sqlx::query_scalar("SELECT page FROM meanings WHERE file = ? AND model = ?")
                .bind(&file)
                .bind(self.model().await?)
                .fetch_all(self.core.library()?.store.pool())
                .await?;
        let pages = 1..=self.core.find().pages(paper_key).await?.len() as i32;
        Ok(pages.filter(|page| !read.contains(page)).collect())
    }

    /// Reads a page, so that questions find it.
    pub(crate) async fn read(&self, paper_key: &str, page: i32) -> Result<(), CoreError> {
        let file = self.core.find().file_of(paper_key).await?;
        let text = self.core.find().pages(paper_key).await?;
        let text = usize::try_from(page - 1).ok().and_then(|at| text.get(at));
        let Some(text) = text.cloned() else {
            return Err(CoreError::InvalidInput(format!("there is no page {page}")));
        };
        let model = self.model().await?;
        let mut vectors: Vec<u8> = Vec::new();
        let machine = self.core.ocr_machine();
        let began = Instant::now();
        let passages = match self.core.asked(Task::Meanings).await? {
            Some(service) => {
                let words = |line: &str| Ok(line.split_whitespace().count());
                let passages = divide(&text, PASSAGE_IN_WORDS, words)?;
                let texts = passages.iter().map(|lines| text_of(&text, *lines));
                let texts: Vec<String> = texts.collect();
                for vector in service.vectors(&texts).await? {
                    vectors.extend(shortened(&vector));
                }
                if !passages.is_empty() {
                    let timed = Timed::of_service(Task::Meanings, &service);
                    let time = began.elapsed();
                    machine.took(timed, time, texts.join("\n"), time);
                }
                passages
            }
            None => {
                let divided = text.clone();
                let passages = self.with_model(move |r| r.divide(&divided)).await?;
                // After the model was loaded.
                let began = Instant::now();
                // One at a time, so that a question comes in between.
                for &lines in &passages {
                    let answer = text_of(&text, lines);
                    let vector = self
                        .with_model(move |r| r.vector(&r.answer(&answer)))
                        .await?;
                    vectors.extend(shortened(&vector));
                }
                if !passages.is_empty() {
                    let timed = machine.timed_here(Fetchable::Meanings)?;
                    let time = began.elapsed();
                    let texts = passages.iter().map(|lines| text_of(&text, *lines));
                    let texts: Vec<String> = texts.collect();
                    machine.took(timed, time, texts.join("\n"), time);
                }
                passages
            }
        };
        if self.model().await? != model {
            return Ok(());
        }
        let mut tx = self.core.library()?.store.begin().await?;
        // The text is another one when a page was read or corrected meanwhile.
        let now: Option<String> = sqlx::query_scalar("SELECT pages FROM texts WHERE file = ?")
            .bind(&file)
            .fetch_optional(&mut *tx)
            .await?;
        if let Some(now) = now {
            let now: Vec<String> = serde_json::from_str(&now)?;
            if usize::try_from(page - 1).ok().and_then(|at| now.get(at)) != Some(&text) {
                return Ok(());
            }
        }
        sqlx::query(
            "INSERT OR REPLACE INTO meanings (file, page, passages, vectors, model) \
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&file)
        .bind(page)
        .bind(serde_json::to_string(&passages)?)
        .bind(vectors)
        .bind(model)
        .execute(&mut *tx)
        .await?;
        Ok(tx.commit().await?)
    }

    /// The passages that are the closest to a question. Fails with
    /// `InvalidInput` when the model is not on this machine.
    pub async fn ask(
        &self,
        question: &str,
        among: Among<'_>,
        most: usize,
    ) -> Result<Answers, CoreError> {
        if question.trim().is_empty() {
            return Ok(Answers::default());
        }
        let find = self.core.find();
        let files = match among {
            Among::Paper(paper_key) => {
                vec![(find.file_of(paper_key).await?, paper_key.to_owned(), None)]
            }
            Among::Projects => find.held_files(true).await?,
            Among::AllHeld => find.held_files(false).await?,
        };
        let asked = question.trim().to_owned();
        let model = self.model().await?;
        let asked = match self.core.asked(Task::Meanings).await? {
            Some(service) => service.vectors(&[asked]).await?.remove(0),
            None => {
                self.with_model(move |reader| reader.vector(&reader.question(&asked)))
                    .await?
            }
        };
        let mut held: HashMap<String, (String, Option<String>)> = HashMap::new();
        for (file, paper_key, title) in files {
            held.entry(file).or_insert((paper_key, title));
        }
        let names: Vec<&String> = held.keys().collect();
        let read: Vec<(String, i32, String, Vec<u8>)> = sqlx::query_as(
            "SELECT file, page, passages, vectors FROM meanings \
             WHERE file IN (SELECT value FROM json_each(?)) AND model = ?",
        )
        .bind(serde_json::to_string(&names)?)
        .bind(&model)
        .fetch_all(self.core.library()?.store.pool())
        .await?;
        let whole: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM texts t WHERE file IN (SELECT value FROM json_each(?)) \
             AND json_array_length(pages) = (SELECT COUNT(*) FROM meanings m \
             WHERE m.file = t.file AND m.model = ?)",
        )
        .bind(serde_json::to_string(&names)?)
        .bind(&model)
        .fetch_one(self.core.library()?.store.pool())
        .await?;
        let unread = names.len() - whole as usize;
        let closest = tokio::task::spawn_blocking(move || closest(&asked, read, most));
        let closest = closest.await.map_err(failed)??;
        let mut passages = Vec::with_capacity(closest.len());
        for (file, page, lines) in closest {
            let (paper_key, title) = &held[&file];
            let text = match find.kept_of(&file).await? {
                Some(text) => text,
                None => find.pages(paper_key).await?,
            };
            let bounds = match find.bounds_of_lines(paper_key, page, lines).await {
                // Its PDF is only in Notion.
                Err(CoreError::NotHeld(_)) => Vec::new(),
                bounds => bounds?,
            };
            passages.push(Passage {
                paper_key: paper_key.clone(),
                title: title.clone(),
                page,
                text: text_of(&text[page as usize - 1], lines),
                bounds,
            });
        }
        Ok(Answers { passages, unread })
    }

    async fn with_model<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Reader) -> Result<T, CoreError> + Send + 'static,
    ) -> Result<T, CoreError> {
        let machine = self.core.ocr_machine();
        machine.require(Fetchable::Meanings)?;
        let (mut loaded, room) = machine.take(Fetchable::Meanings, &machine.meanings).await;
        let folders = machine.folders.clone();
        let model = self.model_here()?;
        let done = behind::run(move || {
            // Another process may have chosen another one.
            *loaded = loaded.take().filter(|loaded| loaded.reader.id == model);
            let work = || {
                let loaded = match &mut *loaded {
                    Some(loaded) => loaded,
                    empty => empty.insert(Loaded {
                        reader: Reader::open(&folders)?,
                    }),
                };
                work(&mut loaded.reader)
            };
            (work(), room)
        });
        let (done, room) = done.await?;
        machine.after_use(ModelKind::Meanings, room);
        done
    }
}

fn text_of(page: &str, (first, last): Lines) -> String {
    let lines = page.split('\n').skip(first).take(last + 1 - first);
    lines.collect::<Vec<_>>().join(" ")
}

/// Into passages of about the same length, as a short rest at the end of a page, such as its foot,
/// would be close to every question.
fn divide(
    page: &str,
    most: usize,
    length_of: impl Fn(&str) -> Result<usize, CoreError>,
) -> Result<Vec<Lines>, CoreError> {
    let mut lengths = Vec::new();
    for (at, line) in page.split('\n').enumerate() {
        let length = length_of(line)?;
        if !line.trim().is_empty() {
            lengths.push((at, length));
        }
    }
    let all: usize = lengths.iter().map(|(_, length)| length).sum();
    let count = all.div_ceil(most).max(1);
    let mut passages: Vec<(usize, Lines)> = Vec::new();
    let mut before = 0;
    for (at, length) in lengths {
        // The passage that the middle of the line falls into.
        let passage = (2 * before + length) * count / (2 * all).max(1);
        before += length;
        match passages.last_mut() {
            Some((last, lines)) if *last == passage => lines.1 = at,
            _ => passages.push((passage, (at, at))),
        }
    }
    Ok(passages.into_iter().map(|(_, lines)| lines).collect())
}

/// A vector with a byte for each number, which finds the same passages. The length says nothing.
fn shortened(vector: &[f32]) -> impl Iterator<Item = u8> + '_ {
    let largest = vector.iter().fold(f32::MIN_POSITIVE, |m, v| m.max(v.abs()));
    let short = move |value: &f32| (value / largest * 127.0).round() as i8;
    vector.iter().map(move |value| short(value) as u8)
}

fn closest(
    asked: &[f32],
    read: Vec<(String, i32, String, Vec<u8>)>,
    most: usize,
) -> Result<Vec<(String, i32, Lines)>, CoreError> {
    let mut all: Vec<(f32, usize, Lines)> = Vec::new();
    for (at, (_, _, passages, vectors)) in read.iter().enumerate() {
        let passages: Vec<Lines> = serde_json::from_str(passages)?;
        for (lines, vector) in passages.into_iter().zip(vectors.chunks_exact(asked.len())) {
            let (mut along, mut square) = (0.0, 0.0);
            for (asked, byte) in asked.iter().zip(vector) {
                let value = f32::from(*byte as i8);
                along += asked * value;
                square += value * value;
            }
            all.push((along / square.sqrt().max(f32::MIN_POSITIVE), at, lines));
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.truncate(most);
    let named = all.into_iter().map(|(_, at, lines)| {
        let (file, page, ..) = &read[at];
        (file.clone(), *page, lines)
    });
    Ok(named.collect())
}

enum Tokens {
    OfApp(Pieces),
    OfChosen(Box<Tokenizer>),
}

impl Tokens {
    /// As the model is given a text, with the tokens that belong around it.
    fn whole(&self, text: &str) -> Result<Vec<u32>, CoreError> {
        match self {
            Tokens::OfApp(pieces) => Ok(pieces.whole(text)),
            Tokens::OfChosen(all) => encoded(all, text, &EncodeOptions::default()),
        }
    }

    fn of(&self, text: &str) -> Result<Vec<u32>, CoreError> {
        match self {
            Tokens::OfApp(pieces) => Ok(pieces.of(text)),
            Tokens::OfChosen(all) => encoded(all, text, &EncodeOptions::no_specials()),
        }
    }
}

fn encoded(all: &Tokenizer, text: &str, options: &EncodeOptions) -> Result<Vec<u32>, CoreError> {
    let encoded = all.encode(text, options).wait().map_err(failed)?;
    Ok(encoded.iter().flat_map(|one| one.ids()).copied().collect())
}

struct Reader {
    id: String,
    model: Session,
    tokens: Tokens,
    pooling: Option<Pooling>,
    question: String,
    answer: String,
}

/// How fast the model is that is chosen in `folders`.
pub(super) fn sample(folders: &Folders, passages: &[&str], run: &Run) -> Result<Sample, CoreError> {
    let mut reader = Reader::open(folders)?;
    reader.vector(&reader.answer(passages[0]))?;
    let first = First::default();
    let began = Instant::now();
    for passage in passages {
        run.require()?;
        reader.vector(&reader.answer(passage))?;
        first.is_here();
    }
    Ok(Sample {
        time: began.elapsed(),
        text: passages.join("\n"),
        ttft: first.after(began),
    })
}

/// The one vector of a text, as models name it that make it themselves.
const WHOLE: &str = "sentence_embedding";
/// The vectors of its tokens.
const EACH: &str = "last_hidden_state";
/// What a model that can also look and listen is given of that.
const SENSES: [&str; 3] = ["image_features", "video_features", "audio_features"];

impl Reader {
    fn open(folders: &Folders) -> Result<Reader, CoreError> {
        let (id, model, tokens, how) = match folders.chosen(Fetchable::Meanings)? {
            Some(chosen) => {
                let files = folders.files_of(Fetchable::Meanings, &chosen);
                let [model, .., tokens] = &files[..] else {
                    return Err(failed("the chosen model has no files"));
                };
                (chosen.id(), model.clone(), tokens.clone(), Some(chosen.how))
            }
            None => {
                // The model looks for them beside itself.
                folders.find(&MEANING_WEIGHTS)?;
                let tokens = folders.find(&MEANING_TOKENS)?;
                (MEANING.id(), folders.find(&MEANING)?, tokens, None)
            }
        };
        let tokens = match how {
            Some(_) => {
                let chosen = tokenizers::from_file(tokens).map_err(failed)?;
                Tokens::OfChosen(Box::new(chosen))
            }
            None => Tokens::OfApp(Pieces::open(&tokens)?),
        };
        let (pooling, question, answer) = match how {
            Some(How::Meanings {
                pooling,
                question,
                answer,
            }) => (pooling, question, answer),
            _ => (None, QUESTION.to_owned(), ANSWER.to_owned()),
        };
        let model = open(environment(folders)?, &model, None, Threads::Behind)?;
        let inputs: Vec<&str> = model.inputs().iter().map(|input| input.name()).collect();
        let known = [
            "input_ids",
            "attention_mask",
            "token_type_ids",
            "position_ids",
        ];
        require_known(&inputs, |name| {
            known.contains(&name) || SENSES.contains(&name) || name.starts_with(PAST)
        })?;
        let has = |name| model.outputs().iter().any(|output| output.name() == name);
        if !has(WHOLE) && !(has(EACH) && pooling.is_some()) {
            return Err(failed(
                "the model does not state how it makes one vector of a text",
            ));
        }
        Ok(Reader {
            id,
            model,
            tokens,
            pooling,
            question,
            answer,
        })
    }

    fn question(&self, text: &str) -> String {
        format!("{}{text}", self.question)
    }

    fn answer(&self, text: &str) -> String {
        format!("{}{text}", self.answer)
    }

    fn divide(&self, page: &str) -> Result<Vec<Lines>, CoreError> {
        divide(page, PASSAGE, |line| Ok(self.tokens.of(line)?.len()))
    }

    fn vector(&mut self, text: &str) -> Result<Vec<f32>, CoreError> {
        let ids: Vec<i64> = self
            .tokens
            .whole(text)?
            .into_iter()
            .map(i64::from)
            .collect();
        let count = ids.len();
        let mut ids = Some(ids);
        let mut inputs: Vec<(Cow<str>, SessionInputValue)> = Vec::new();
        for input in self.model.inputs() {
            let name = input.name().to_owned();
            if name.starts_with(PAST) {
                continue;
            }
            if SENSES.contains(&name.as_str()) {
                let none = Tensor::<f32>::new(self.model.allocator(), [0_usize, 512]);
                inputs.push((name.into(), none.map_err(failed)?.into()));
                continue;
            }
            let numbers = match name.as_str() {
                "input_ids" => ids.take().unwrap_or_default(),
                "attention_mask" => vec![1; count],
                "position_ids" => (0..count as i64).collect(),
                _ => vec![0; count],
            };
            let numbers = Tensor::from_array(([1, count], numbers)).map_err(failed)?;
            inputs.push((name.into(), numbers.into()));
        }
        for (name, nothing) in nothing_kept(&self.model, None)? {
            inputs.push((format!("{PAST}{name}").into(), nothing.into()));
        }
        let output = self.model.run(inputs).map_err(failed)?;
        if let Some(whole) = output.get(WHOLE) {
            return numbers_of(whole);
        }
        let each = numbers_of(&output[EACH])?;
        let length = each.len() / count.max(1);
        let mut tokens = each.chunks_exact(length.max(1));
        let vector = match self.pooling {
            Some(Pooling::First) => tokens.next().map(<[f32]>::to_vec),
            Some(Pooling::Last) => tokens.next_back().map(<[f32]>::to_vec),
            // Its length says nothing, so the sum does.
            _ => tokens.next().map(|first| {
                tokens.fold(first.to_vec(), |mut sum, token| {
                    sum.iter_mut()
                        .zip(token)
                        .for_each(|(sum, value)| *sum += value);
                    sum
                })
            }),
        };
        vector.ok_or_else(|| failed("the model gave no vector"))
    }
}
