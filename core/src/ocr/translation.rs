//! Translates English text of a paper into Korean, with the words of a list for its terms.

use super::about::Timed;
use super::chosen::{require_known, How, Purpose};
use super::engine::{
    environment, failed, nothing_kept, numbers_of, open, open_graph, Threads, PAST,
};
use super::model::{Fetchable, Folders, TRANSLATION, TRANSLATION_TOKENS, TRANSLATION_WEIGHTS};
use super::scored::{with_scored_from, SCORED_FROM};
use super::speed::{First, Run, Sample};
use super::table::Table;
use super::{return_freed_memory, ModelKind, Presence};
use crate::apis::Task;
use crate::error::CoreError;
use crate::facade::Core;
use crate::vocabulary::Word;
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor};
use serde::Serialize;
use std::borrow::Cow;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Instant;
use tokenizers::{DecodeOptions, EncodeOptions, Tokenizer};

/// More are hardly faster.
const MOST_THREADS: usize = 4;
const END: u32 = 120_020;
/// As the model was taught to be asked.
const BEFORE: &str = "<｜hy_begin▁of▁sentence｜><｜hy_User｜>";
const AFTER: &str = "<｜hy_Assistant｜>";
/// A question is read in pieces of so many tokens, so that it can be stopped between them.
const PIECE: usize = 32;
/// A model that repeats itself would never end.
const LONGEST: usize = 4096;
const TOKENS: &str = "input_ids";
const VECTORS: &str = "inputs_embeds";

/// An English term, and the Korean word for it, on each line. A term that stays English is there
/// twice, with Korean in brackets that ends in a sound that takes the same particles.
const TERMS: &str = include_str!("../../assets/terms.txt");
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Term {
    /// Which word of the text it begins at.
    pub at: usize,
    /// As it is written in the vocabulary of the user or in the list.
    pub word: Word,
    #[serde(skip)]
    english: String,
    #[serde(skip)]
    korean: String,
    /// The translation has the English.
    #[serde(skip)]
    stays: bool,
}

/// What is known of a translation while it is written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Translated {
    /// All of the translation so far.
    Text {
        text: String,
    },
    Term(Term),
}

#[derive(Default)]
pub(super) struct Kept {
    pub(super) model: Arc<tokio::sync::Mutex<Option<Translator>>>,
    /// Counts what was asked for. Only the last is worth to go on with.
    asked: Arc<AtomicU64>,
}

pub struct Translations<'a> {
    core: &'a Core,
}

impl Core {
    pub fn translations(&self) -> Translations<'_> {
        Translations { core: self }
    }
}

impl Translations<'_> {
    pub fn presence(&self) -> Presence {
        self.core.ocr_machine().presence(Fetchable::Translation)
    }

    /// Brings the model onto this machine and returns when it is here, or when
    /// [`Self::stop_fetching`] ended it.
    pub async fn fetch(&self) -> Result<(), CoreError> {
        let machine = self.core.ocr_machine();
        machine.fetch(Fetchable::Translation).await?;
        let choices = self.core.model_choices();
        let is_chosen = choices.chosen(Purpose::Translation)?.is_some();
        if !is_chosen || !machine.folders.has(Fetchable::Translation) {
            return Ok(());
        }
        // One that does not work gives way to the model the app was made with.
        let tried = self.with_model(|model| model.is_working()).await;
        self.end().await;
        if tried.is_err() {
            choices.unchoose(Purpose::Translation).await?;
        }
        tried.map_err(|e| CoreError::UnusableModel(e.to_string()))
    }

    pub fn stop_fetching(&self) {
        let machine = self.core.ocr_machine();
        machine.stop_fetching(Fetchable::Translation);
    }

    pub async fn remove(&self) -> Result<(), CoreError> {
        self.end().await;
        let folders = &self.core.ocr_machine().folders;
        folders.remove(Fetchable::Translation)
    }

    /// Loads the model, which stays in memory until [`Self::end`]. Fails with `InvalidInput` when
    /// it is not on this machine.
    /// With a service there is nothing to load, and it fails with `NoServiceKey` without a key.
    pub async fn start(&self) -> Result<(), CoreError> {
        match self.core.asked(Task::Translation).await? {
            Some(_) => Ok(()),
            None => self.with_model(|_| Ok(())).await,
        }
    }

    /// Stops what is being translated and takes the model out of memory.
    pub async fn end(&self) {
        self.stop();
        self.core.ocr_machine().free(ModelKind::Translation).await;
        return_freed_memory();
    }

    pub fn stop(&self) {
        self.kept().asked.fetch_add(1, Ordering::SeqCst);
    }

    /// Tells the terms of the list that the text has, then the translation while it is written.
    /// Stops what was being translated before. Gives `false` when it was stopped itself.
    pub async fn translate(
        &self,
        text: &str,
        tell: impl Fn(Translated) + Send + Sync + 'static,
    ) -> Result<bool, CoreError> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let asked = self.kept().asked.clone();
        let own = asked.fetch_add(1, Ordering::SeqCst) + 1;
        if text.is_empty() {
            return Ok(true);
        }
        let places = places_in(&text, &self.core.vocabulary().words()?);
        let terms = terms_of(&places);
        for term in &terms {
            tell(Translated::Term(term.clone()));
        }
        let goes_on = move || asked.load(Ordering::SeqCst) == own;
        if let Some(service) = self.core.asked(Task::Translation).await? {
            let instruction = self.core.translation_instruction().await?;
            let timed = Timed::of_service(Task::Translation, &service);
            let began = Instant::now();
            let tell = timing(self.core.clone(), timed.clone(), began, tell);
            let translated = service
                .translate(&text, &places, &instruction, &goes_on, &tell)
                .await?;
            let is_whole = translated.is_some();
            if let Some(text) = translated {
                self.core.ocr_machine().wrote(timed, text, began.elapsed());
            }
            return Ok(is_whole);
        }
        let core = self.core.clone();
        let timed = core.ocr_machine().timed_here(Fetchable::Translation)?;
        self.with_model(move |model| {
            let began = Instant::now();
            let tell = timing(core.clone(), timed.clone(), began, tell);
            let translated = model.translate(&text, &terms, &goes_on, &tell)?;
            let is_whole = translated.is_some();
            if let Some(text) = translated {
                core.ocr_machine().wrote(timed, text, began.elapsed());
            }
            Ok(is_whole)
        })
        .await
    }

    /// The terms of the list and of the user that stand on a page, in the order of its text.
    pub async fn terms_on(&self, paper_key: &str, page: i32) -> Result<Vec<Term>, CoreError> {
        let pages = self.core.find().pages(paper_key).await?;
        let page = usize::try_from(page - 1).ok().and_then(|at| pages.get(at));
        let lines = page.into_iter().flat_map(|page| page.split('\n'));
        let lines = lines.map(str::to_owned).collect();
        let text = self.core.find().running_text(paper_key, lines).await?;
        Ok(terms_of(&places_in(
            &text,
            &self.core.vocabulary().words()?,
        )))
    }

    fn kept(&self) -> &Kept {
        &self.core.ocr_machine().translation
    }

    async fn with_model<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Translator) -> Result<T, CoreError> + Send + 'static,
    ) -> Result<T, CoreError> {
        let machine = self.core.ocr_machine();
        machine.require(Fetchable::Translation)?;
        let kept = &self.kept().model;
        let (mut loaded, room) = machine.take(Fetchable::Translation, kept).await;
        let folders = machine.folders.clone();
        let done = tokio::task::spawn_blocking(move || {
            let work = || match &mut *loaded {
                Some(model) => work(model),
                empty => work(empty.insert(Translator::open(&folders)?)),
            };
            (work(), room)
        });
        let (done, room) = done.await.map_err(failed)?;
        machine.after_use(ModelKind::Translation, room);
        done
    }
}

/// Keeps how long the first words of a translation took.
fn is_begun(told: &Translated) -> bool {
    matches!(told, Translated::Text { text } if !text.is_empty())
}

fn timing(
    core: Core,
    timed: Timed,
    began: Instant,
    tell: impl Fn(Translated) + Send + Sync + 'static,
) -> impl Fn(Translated) + Send + Sync + 'static {
    let timed = Mutex::new(Some(timed));
    move |told| {
        let is_first = is_begun(&told);
        let mut timed = timed.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(timed) = timed.take_if(|_| is_first) {
            core.ocr_machine().began_after(timed, began.elapsed());
        }
        tell(told);
    }
}

/// How fast the model is that is chosen in `folders`.
pub(super) fn sample(folders: &Folders, text: &str, run: &Run) -> Result<Sample, CoreError> {
    let mut model = Translator::open(folders)?;
    model.is_working()?;
    let began = Instant::now();
    let first = First::default();
    let tell = |told| {
        if is_begun(&told) {
            first.is_here();
        }
    };
    let translated = model.translate(text, &[], &|| run.goes_on(), &tell)?;
    let time = began.elapsed();
    run.require()?;
    Ok(Sample {
        text: translated.unwrap_or_default(),
        ttft: first.after(began),
        time,
    })
}

pub(super) struct Translator {
    /// The model that comes with the app.
    is_own: bool,
    model: Session,
    tokens: Tokenizer,
    before: String,
    after: String,
    ends: Vec<u32>,
    /// What stands before a question asks for the translation already.
    only_translates: bool,
    /// For a model that takes the vectors of the tokens and not the tokens.
    table: Option<Table>,
    /// How long the vectors are that it keeps, when it does not say so itself.
    kept_length: Option<usize>,
    /// Which tokens have Chinese or Japanese letters, which models mix into Korean.
    foreign: Vec<bool>,
}

/// What the model has read and written so far, as it keeps it.
struct Written {
    length: usize,
    kept: Vec<(String, DynValue)>,
}

impl Translator {
    fn open(folders: &Folders) -> Result<Translator, CoreError> {
        let (model, tokens, how) = match folders.chosen(Fetchable::Translation)? {
            Some(chosen) => {
                let files = folders.files_of(Fetchable::Translation, &chosen);
                let [model, .., tokens] = &files[..] else {
                    return Err(failed("the chosen model has no files"));
                };
                (model.clone(), tokens.clone(), Some(chosen.how))
            }
            None => {
                // The model looks for them beside itself.
                folders.find(&TRANSLATION_WEIGHTS)?;
                let tokens = folders.find(&TRANSLATION_TOKENS)?;
                (folders.find(&TRANSLATION)?, tokens, None)
            }
        };
        let is_own = how.is_none();
        let (before, after, ends, only_translates, takes_vectors, kept_length) = match how {
            Some(How::Translation {
                before,
                after,
                ends,
                only_translates,
                takes_vectors,
                kept_length,
            }) => {
                let vectors = (takes_vectors, kept_length);
                (before, after, ends, only_translates, vectors.0, vectors.1)
            }
            _ => {
                let (before, after) = (BEFORE.to_owned(), AFTER.to_owned());
                (before, after, vec![END], false, false, None)
            }
        };
        let table = takes_vectors.then(|| Table::open(&model)).transpose()?;
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let threads = Threads::Some(cores.min(MOST_THREADS));
        let environment = environment(folders)?;
        let model = match (is_own, model.parent()) {
            (true, Some(folder)) => {
                let graph = with_scored_from(std::fs::read(&model)?)?;
                open_graph(environment, &graph, folder, threads)?
            }
            _ => open(environment, &model, None, threads)?,
        };
        let inputs: Vec<&str> = model.inputs().iter().map(|input| input.name()).collect();
        let known = [
            if table.is_some() { VECTORS } else { TOKENS },
            "attention_mask",
            "position_ids",
            "num_logits_to_keep",
            SCORED_FROM,
        ];
        require_known(&inputs, |name| {
            known.contains(&name) || name.starts_with(PAST)
        })?;
        if !inputs.iter().any(|name| name.starts_with(PAST)) {
            return Err(failed("the model does not keep what it has read"));
        }
        let mut opened = Translator {
            is_own,
            model,
            tokens: tokenizers::from_file(tokens).map_err(failed)?,
            before,
            after,
            ends,
            only_translates,
            table,
            kept_length,
            foreign: Vec::new(),
        };
        let tokens: Vec<u32> = opened
            .tokens
            .get_vocab(true)
            .map(|(_, token)| token)
            .collect();
        let count = tokens.iter().max().map_or(0, |last| *last as usize + 1);
        opened.foreign = vec![false; count];
        for token in tokens {
            opened.foreign[token as usize] = opened.text(&[token])?.chars().any(is_foreign);
        }
        Ok(opened)
    }

    /// Fails when it cannot write a word.
    fn is_working(&mut self) -> Result<(), CoreError> {
        let mut written = self.nothing()?;
        let asked = self.asked("a");
        self.read(&mut written, &asked, &|| true).map(|_| ())
    }

    fn asked(&self, question: &str) -> String {
        format!("{}{question}{}", self.before, self.after)
    }

    fn question(&self, text: &str, terms: &[Term]) -> String {
        // A model that only translates would translate the terms too, and may end after them.
        if self.only_translates {
            return text.to_owned();
        }
        // A reading in the place of the English would be written down, and misspelled.
        let korean = |term: &Term| match term.stays {
            true => term.english.clone(),
            false => term.korean.clone(),
        };
        let list = |means: &str| -> String {
            let line = |term: &Term| format!("{} {means} {}\n", term.english, korean(term));
            terms.iter().map(line).collect()
        };
        match (self.is_own, terms.is_empty()) {
            (true, true) => format!(
                "将以下文本翻译为韩语，注意只需要输出翻译后的结果，不要额外解释：\n\n{text}"
            ),
            // The model was published with a wording for terms too. With that it at times gives the
            // list back before the text, or in its place. This is the one for what is known about a
            // text.
            (true, false) => format!(
                "【背景信息】\n{}\n请结合背景信息将以下文本翻译为韩语。\n\n【待翻译文本】\n{text}",
                list("翻译成")
            ),
            (false, _) => {
                let reference = match terms.is_empty() {
                    true => String::new(),
                    false => format!(
                        "Reference the following translations:\n{}\n",
                        list("translates to")
                    ),
                };
                format!(
                    "{reference}Translate the following text into Korean. Note that you must ONLY \
                     output the translated result without any additional explanation:\n\n{text}"
                )
            }
        }
    }

    /// `None` when it was stopped.
    fn translate(
        &mut self,
        text: &str,
        terms: &[Term],
        goes_on: &impl Fn() -> bool,
        tell: &impl Fn(Translated),
    ) -> Result<Option<String>, CoreError> {
        let question = self.question(text, terms);
        let mut written = self.nothing()?;
        let mut next = self.read(&mut written, &self.asked(&question), goes_on)?;
        let mut answer = Vec::new();
        while let Some(token) = next {
            let is_end = self.ends.contains(&token) || answer.len() == LONGEST;
            if !is_end {
                answer.push(token);
            }
            let mut text = self.text(&answer)?;
            // A letter can take several tokens.
            if is_end || !text.ends_with(char::REPLACEMENT_CHARACTER) {
                text = in_english(text.trim(), terms, is_end);
                text = with_particles(&text, terms, is_end);
                tell(Translated::Text { text: text.clone() });
            }
            if is_end {
                return Ok(Some(text));
            }
            next = self.run(&mut written, &[token], true, goes_on)?;
        }
        Ok(None)
    }

    fn text(&self, tokens: &[u32]) -> Result<String, CoreError> {
        let options = DecodeOptions::default();
        self.tokens.decode(tokens, &options).map_err(failed)
    }

    fn nothing(&self) -> Result<Written, CoreError> {
        let kept = nothing_kept(&self.model, self.kept_length)?;
        Ok(Written { length: 0, kept })
    }

    /// The likeliest token after a text. `None` when it was stopped.
    fn read(
        &mut self,
        written: &mut Written,
        text: &str,
        goes_on: &impl Fn() -> bool,
    ) -> Result<Option<u32>, CoreError> {
        let options = EncodeOptions::no_specials();
        let encoded = self.tokens.encode(text, &options).wait().map_err(failed)?;
        let ids: Vec<u32> = encoded.iter().flat_map(|one| one.ids()).copied().collect();
        let mut next = None;
        let mut pieces = ids.chunks(PIECE).peekable();
        while let Some(piece) = pieces.next() {
            let is_last = pieces.peek().is_none();
            next = self.run(written, piece, is_last, goes_on)?;
            if next.is_none() {
                break;
            }
        }
        Ok(next)
    }

    /// The likeliest next token, which only counts when more tokens do not follow.
    fn run(
        &mut self,
        written: &mut Written,
        tokens: &[u32],
        is_last: bool,
        goes_on: &impl Fn() -> bool,
    ) -> Result<Option<u32>, CoreError> {
        if !goes_on() {
            return Ok(None);
        }
        let from = written.length as i64;
        written.length += tokens.len();
        let shape = [1, tokens.len()];
        let ids: Vec<i64> = tokens.iter().map(|token| i64::from(*token)).collect();
        let places: Vec<i64> = (from..written.length as i64).collect();
        let all = vec![1_i64; written.length];
        let mut inputs: Vec<(Cow<str>, SessionInputValue)> = Vec::new();
        let mut give = |name: &'static str, shape: Vec<usize>, numbers: Vec<i64>| {
            if self.model.inputs().iter().any(|input| input.name() == name) {
                let numbers = Tensor::from_array((shape, numbers)).map_err(failed)?;
                inputs.push((name.into(), numbers.into()));
            }
            Ok::<_, CoreError>(())
        };
        give(TOKENS, shape.to_vec(), ids)?;
        give("attention_mask", vec![1, all.len()], all)?;
        give("position_ids", shape.to_vec(), places)?;
        give("num_logits_to_keep", Vec::new(), vec![1])?;
        // Of the last piece all are scored, as a score can differ in its last bits with how many are.
        let scored = if is_last { tokens.len() as i64 } else { 1 };
        give(SCORED_FROM, vec![1], vec![-scored])?;
        if let Some(table) = &mut self.table {
            let shape = [1, tokens.len(), table.length()];
            let vectors = Tensor::from_array((shape, table.vectors(tokens)?)).map_err(failed)?;
            inputs.push((VECTORS.into(), vectors.into()));
        }
        for (name, value) in &written.kept {
            inputs.push((format!("{PAST}{name}").into(), value.into()));
        }
        let mut output = self.model.run(inputs).map_err(failed)?;
        let sure = &output["logits"];
        let count = sure.shape().last().map_or(0, |count| *count as usize);
        let sure = numbers_of(sure)?;
        let last = (0_u32..).zip(&sure[sure.len() - count..]);
        let likeliest = last.filter(|(token, _)| self.foreign.get(*token as usize) != Some(&true));
        let likeliest = likeliest.max_by(|a, b| a.1.total_cmp(b.1));
        let next = likeliest.map(|(token, _)| token);
        for (name, value) in &mut written.kept {
            let present = format!("present.{name}");
            *value = output.remove(&present).ok_or_else(|| failed(present))?;
        }
        Ok(next)
    }
}

/// Puts the terms that stay English in the place of their reading, which the model writes at times.
/// What may still become a term is left out until the end.
fn in_english(text: &str, terms: &[Term], is_end: bool) -> String {
    let mut stay: Vec<&Term> = terms.iter().filter(|term| term.stays).collect();
    stay.sort_by_key(|term| std::cmp::Reverse(term.korean.len()));
    let mut done = String::with_capacity(text.len());
    let mut rest = text;
    'text: while let Some(letter) = rest.chars().next() {
        for term in &stay {
            match begins_with(rest, &term.korean) {
                Begins::Whole(length) => {
                    done.push_str(&term.english);
                    rest = &rest[length..];
                    continue 'text;
                }
                Begins::Partly if !is_end => return done,
                _ => {}
            }
        }
        done.push(letter);
        rest = &rest[letter.len_utf8()..];
    }
    done
}

enum Begins {
    /// With so many bytes of the text.
    Whole(usize),
    /// The text ends before.
    Partly,
    No,
}

/// The model may write a hyphen or nothing in the place of a space.
fn begins_with(text: &str, korean: &str) -> Begins {
    let mut length = 0;
    for expected in korean.chars() {
        match (expected, text[length..].chars().next()) {
            (' ', Some(' ' | '-')) => length += 1,
            (' ', _) => {}
            (_, None) => return Begins::Partly,
            (_, Some(letter)) if letter == expected => length += letter.len_utf8(),
            _ => return Begins::No,
        }
    }
    Begins::Whole(length)
}

/// A particle of Korean after a consonant, and after a vowel.
const PARTICLES: [(&str, &str); 5] = [
    ("은", "는"),
    ("이", "가"),
    ("을", "를"),
    ("과", "와"),
    ("으로", "로"),
];

/// The particles after the terms that stay English follow how these are said, which the model
/// cannot tell from the letters.
fn with_particles(text: &str, terms: &[Term], is_end: bool) -> String {
    let mut said: Vec<&Term> = terms.iter().filter(|term| term.stays).collect();
    said.sort_by_key(|term| std::cmp::Reverse(term.english.len()));
    let mut done = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let term = said.iter().find_map(|term| {
            let (written, after) = rest.split_at_checked(term.english.len())?;
            let is_same = written.eq_ignore_ascii_case(&term.english);
            is_same.then_some((written, after, last_sound(&term.korean)?))
        });
        let Some((written, after, last)) = term else {
            done.push(letter);
            rest = &rest[letter.len_utf8()..];
            continue;
        };
        done.push_str(written);
        rest = after;
        for (consonant, vowel) in PARTICLES {
            let Some((found, after)) = [consonant, vowel]
                .into_iter()
                .find_map(|one| Some((one, rest.strip_prefix(one)?)))
            else {
                continue;
            };
            // Otherwise it may be the beginning of another word.
            if after
                .chars()
                .next()
                .map_or(is_end, |next| !next.is_alphanumeric())
            {
                let is_vowel = match last {
                    Sound::Vowel => true,
                    Sound::L => vowel == "로",
                    Sound::Consonant => false,
                };
                done.push_str(if is_vowel { vowel } else { consonant });
                rest = &rest[found.len()..];
            }
            break;
        }
    }
    done
}

enum Sound {
    Vowel,
    L,
    Consonant,
}

/// What a word in Hangul ends with.
fn last_sound(word: &str) -> Option<Sound> {
    let last = u32::from(word.chars().next_back()?);
    // Each syllable of Unicode has 28 forms, the first without a consonant at its end.
    let syllables = 0xac00..=0xd7a3;
    syllables
        .contains(&last)
        .then(|| match (last - 0xac00) % 28 {
            0 => Sound::Vowel,
            8 => Sound::L,
            _ => Sound::Consonant,
        })
}

/// Kana and Chinese characters.
fn is_foreign(letter: char) -> bool {
    matches!(letter, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}')
}

/// The words as they stand in the text, a hyphen being a part of a word.
fn words_of(text: &str) -> Vec<&str> {
    text.split(|c: char| !c.is_alphanumeric() && c != '-')
        .map(|word| word.trim_matches('-'))
        .filter(|word| !word.is_empty())
        .collect()
}

/// Small letters, and without the ending of a plural.
fn plain(word: &str) -> String {
    let word = word.to_lowercase();
    match word.strip_suffix('s') {
        Some(one) if !one.ends_with('s') => one.to_owned(),
        _ => word,
    }
}

/// The parts of the words, as "cross-entropy" stands for "cross entropy" too, and the word each is
/// from.
fn parts(words: &[&str]) -> Vec<(usize, String)> {
    let parts = words.iter().enumerate();
    let parts = parts.flat_map(|(at, word)| word.split('-').map(move |part| (at, plain(part))));
    parts.filter(|(_, part)| !part.is_empty()).collect()
}

struct Listed {
    parts: Vec<String>,
    term: Term,
}

fn listed(word: Word) -> Listed {
    let Word {
        english, korean, ..
    } = &word;
    let stays = word.written() == english;
    let parts = parts(&words_of(english)).into_iter();
    Listed {
        parts: parts.map(|(_, part)| part).collect(),
        term: Term {
            at: 0,
            english: english.to_owned(),
            korean: word.sound().unwrap_or(korean).to_owned(),
            stays,
            word,
        },
    }
}

/// Where a text has a term.
pub(super) struct Place {
    term: Term,
    /// From its first word to its last, in the bytes of the text.
    pub(super) range: Range<usize>,
    /// It is not only a part of a word with a hyphen.
    pub(super) is_whole: bool,
}

impl Place {
    pub(super) fn english(&self) -> &str {
        &self.term.english
    }

    pub(super) fn korean(&self) -> &str {
        &self.term.korean
    }

    /// The translation has the English.
    pub(super) fn stays(&self) -> bool {
        self.term.stays
    }
}

/// The list that comes with the app.
pub fn listed_words() -> Vec<Word> {
    let lines = TERMS.lines().filter_map(|line| line.split_once(" = "));
    lines
        .map(|(english, korean)| Word {
            english: english.to_owned(),
            korean: korean.to_owned(),
            is_starred: false,
        })
        .collect()
}

/// Where the text has terms of the list and of the user, the longer one where two begin.
fn places_in(text: &str, own_words: &[Word]) -> Vec<Place> {
    static LISTED: LazyLock<Vec<Listed>> =
        LazyLock::new(|| listed_words().into_iter().map(listed).collect());
    // Of two that are as long the last is taken: the user's before the list, and the first of the
    // user's.
    let own_words = own_words.iter().rev();
    let own = own_words.cloned().map(|word| {
        let is_silent = word.korean == word.english;
        let mut own = listed(word);
        let is_term = |listed: &&Listed| listed.term.stays && listed.parts == own.parts;
        if let Some(known) = LISTED.iter().filter(|_| is_silent).find(is_term) {
            own.term.korean = known.term.korean.clone();
        }
        own
    });
    let own: Vec<Listed> = own.collect();
    let words = words_of(text);
    let start_of = |at: usize| words[at].as_ptr() as usize - text.as_ptr() as usize;
    let parts = parts(&words);
    let word_of = |part: usize| parts.get(part).map(|(at, _)| *at);
    let mut places: Vec<Place> = Vec::new();
    let mut from = 0;
    while from < parts.len() {
        let is_here = |listed: &&Listed| {
            let here = parts[from..].iter().map(|(_, part)| part);
            parts.len() - from >= listed.parts.len() && here.zip(&listed.parts).all(|(a, b)| a == b)
        };
        let here = LISTED.iter().chain(&own).filter(is_here);
        let Some(longest) = here.max_by_key(|listed| listed.parts.len()) else {
            from += 1;
            continue;
        };
        let next = from + longest.parts.len();
        let (first, last) = (parts[from].0, parts[next - 1].0);
        places.push(Place {
            term: Term {
                at: first,
                ..longest.term.clone()
            },
            range: start_of(first)..start_of(last) + words[last].len(),
            is_whole: (from == 0 || word_of(from - 1) != Some(first))
                && word_of(next) != Some(last),
        });
        from = next;
    }
    places
}

/// Each once, where it stands first.
fn terms_of(places: &[Place]) -> Vec<Term> {
    let mut terms: Vec<Term> = Vec::new();
    for Place { term, .. } in places {
        if terms.iter().all(|known| known.english != term.english) {
            terms.push(term.clone());
        }
    }
    terms
}
