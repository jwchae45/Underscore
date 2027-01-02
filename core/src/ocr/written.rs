//! Reads a formula with a model of the user's choice, whose one half sees a picture and whose other
//! half writes what it shows.

use super::about::Pace;
use super::chosen::require_known;
use super::engine::{environment, failed, nothing_kept, numbers_of, open, Threads, PAST};
use super::formula::{likeliest, PRINT_BELOW};
use super::model::Folders;
use super::resize::{resize, CATMULL_ROM, TRIANGLE};
use crate::error::CoreError;
use image::{GrayImage, Luma};
use ort::session::{RunOptions, Session};
use ort::value::{DynValue, Tensor};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Instant;
use tokenizers::{DecodeOptions, Tokenizer};

const SEEN: &str = "encoder_hidden_states";
/// Whether the model goes on from what it keeps, or reads all of the text.
const GOES_ON: &str = "use_cache_branch";

/// How many tokens are guessed at once for a model that reads all of the text at every step.
const GUESSED: usize = 8;

/// What a model of this kind states of itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Manner {
    pub width: u32,
    pub height: u32,
    /// The whole of the picture in the middle of black, and not stretched.
    pub is_fitted: bool,
    pub is_cubic: bool,
    /// What a shade is multiplied with, and then the mean and the spread of each color.
    pub factor: f32,
    pub mean: Vec<f32>,
    pub spread: Vec<f32>,
    pub begin: u32,
    pub ends: Vec<u32>,
    /// The model knows no place of a token after so many.
    pub longest: usize,
}

pub(super) struct Writer {
    picture: Session,
    text: Session,
    tokens: Tokenizer,
    keeps: bool,
    manner: Manner,
}

impl Writer {
    pub fn open(
        folders: &Folders,
        [picture, text, tokens]: [&Path; 3],
        manner: Manner,
    ) -> Result<Writer, CoreError> {
        let environment = environment(folders)?;
        let picture = open(environment, picture, None, Threads::Behind)?;
        let text = open(environment, text, None, Threads::Behind)?;
        let names = |model: &Session| -> Vec<String> {
            let inputs = model.inputs().iter();
            inputs.map(|input| input.name().to_owned()).collect()
        };
        let (seen, written) = (names(&picture), names(&text));
        let all = |names: &[String], known: &dyn Fn(&str) -> bool| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            require_known(&names, known)
        };
        all(&seen, &|name| name == "pixel_values")?;
        let keeps = written.iter().any(|name| name == GOES_ON);
        all(&written, &|name| {
            ["input_ids", SEEN, GOES_ON].contains(&name) || (keeps && name.starts_with(PAST))
        })?;
        Ok(Writer {
            picture,
            text,
            tokens: tokenizers::from_file(tokens).map_err(failed)?,
            keeps,
            manner,
        })
    }

    /// Fails when it cannot write a word.
    pub fn is_working(&mut self, run: &RunOptions) -> Result<(), CoreError> {
        let seen = self.see(&GrayImage::from_pixel(64, 64, Luma([255])), run)?;
        // The second token is the first that is written with what the model keeps.
        self.write(&seen, 3, run).map(|_| ())
    }

    pub fn read(
        &mut self,
        picture: &GrayImage,
        run: &RunOptions,
    ) -> Result<(String, Pace), CoreError> {
        if picture.pixels().all(|shade| shade[0] >= PRINT_BELOW) {
            return Ok(Default::default());
        }
        let seen = self.see(picture, run)?;
        let (tokens, pace) = self.write(&seen, self.manner.longest, run)?;
        let options = DecodeOptions::default();
        let text = self.tokens.decode(&tokens, &options).map_err(failed)?;
        Ok((undelimited(&text).to_owned(), pace))
    }

    fn see(&mut self, picture: &GrayImage, run: &RunOptions) -> Result<DynValue, CoreError> {
        let manner = &self.manner;
        let picture = manner.prepared(picture);
        let colors = manner.mean.iter().zip(&manner.spread);
        let input: Vec<f32> = colors
            .flat_map(|(mean, spread)| {
                let shades = picture.pixels();
                shades.map(move |shade| (f32::from(shade[0]) * manner.factor - mean) / spread)
            })
            .collect();
        let (rows, columns) = (picture.height() as usize, picture.width() as usize);
        let input = Tensor::from_array(([1, manner.mean.len(), rows, columns], input));
        let input = ort::inputs!["pixel_values" => input.map_err(failed)?];
        let seen = self.picture.run_with_options(input, run).map_err(failed)?;
        let (_, seen) = seen
            .into_iter()
            .next()
            .ok_or_else(|| failed("nothing was seen"))?;
        Ok(seen)
    }

    /// The tokens for what was seen, of at most so many with the one that begins them.
    fn write(
        &mut self,
        seen: &DynValue,
        longest: usize,
        run: &RunOptions,
    ) -> Result<(Vec<u32>, Pace), CoreError> {
        let mut kept = match self.keeps {
            true => nothing_kept(&self.text, None)?,
            false => Vec::new(),
        };
        let mut text = vec![self.manner.begin];
        let (mut first, mut pace) = (None, Pace::default());
        while text.len() < longest {
            let goes_on = self.keeps && text.len() > 1;
            let from = if goes_on { text.len() - 1 } else { 0 };
            // It says what follows each token it reads, so guesses are checked at no cost, and only
            // what it says is written.
            let guessed = match self.keeps {
                true => &[],
                false => repeated(&text, GUESSED.min(longest - text.len() - 1)),
            };
            let guessed = guessed.to_vec();
            let ids = text[from..].iter().chain(&guessed);
            let ids: Vec<i64> = ids.map(|token| i64::from(*token)).collect();
            let read = ids.len();
            let ids = Tensor::from_array(([1, ids.len()], ids)).map_err(failed)?;
            let mut inputs = ort::inputs!["input_ids" => ids, SEEN => seen];
            if self.keeps {
                let goes_on = Tensor::from_array(([1], vec![goes_on])).map_err(failed)?;
                inputs.push((GOES_ON.into(), goes_on.into()));
            }
            for (name, value) in &kept {
                inputs.push((format!("{PAST}{name}").into(), value.into()));
            }
            let mut output = self.text.run_with_options(inputs, run).map_err(failed)?;
            let sure = output
                .get("logits")
                .ok_or_else(|| failed("the model writes nothing"))?;
            let sure = numbers_of(sure)?;
            let classes = sure.len() / read;
            let said = sure.chunks_exact(classes).skip(read - guessed.len() - 1);
            let mut guessed = guessed.iter();
            let mut is_end = false;
            for next in said.map(|row| likeliest(row) as u32) {
                is_end = self.manner.ends.contains(&next);
                if is_end {
                    break;
                }
                text.push(next);
                if guessed.next() != Some(&next) {
                    break;
                }
            }
            let count = text.len() + usize::from(is_end);
            let (before, began) = *first.get_or_insert_with(|| (count, Instant::now()));
            pace.tokens = count - before;
            pace.time = began.elapsed();
            if is_end {
                break;
            }
            for (name, value) in &mut kept {
                // What it keeps of the picture is complete after the first step, and empty in what
                // later ones give.
                if !goes_on || !name.contains("encoder") {
                    let present = format!("present.{name}");
                    *value = output.remove(&present).ok_or_else(|| failed(present))?;
                }
            }
        }
        text.remove(0);
        Ok((text, pace))
    }
}

impl Manner {
    fn prepared(&self, picture: &GrayImage) -> GrayImage {
        let (width, height) = (self.width, self.height);
        let filter = match self.is_cubic {
            true => &CATMULL_ROM,
            false => &TRIANGLE,
        };
        if !self.is_fitted {
            return resize(picture, width, height, filter);
        }
        // In two steps, as the pictures were made that such a model was trained with.
        let (w, h) = (picture.width().max(1), picture.height().max(1));
        let (shorter, side) = (w.min(h), width.min(height));
        let longer =
            |length: u32| (u64::from(length) * u64::from(side) / u64::from(shorter)) as u32;
        let (w, h) = (longer(w), longer(h));
        let large = resize(picture, w, h, filter);
        let (mut columns, mut rows) = (w.min(width), h.min(height));
        let part = |of: u32, by: u32, all: u32| {
            ((u64::from(of) * u64::from(by) / u64::from(all)) as u32).max(1)
        };
        match h > w {
            true => columns = part(w, rows, h),
            false if w > h => rows = part(h, columns, w),
            false => {}
        }
        let small = resize(&large, columns, rows, filter);
        let mut whole = GrayImage::new(width, height);
        let middle = |all: u32, part: u32| i64::from(all.saturating_sub(part) / 2);
        let (left, top) = (middle(width, columns), middle(height, rows));
        image::imageops::replace(&mut whole, &small, left, top);
        whole
    }
}

/// What followed the last time that a text went on as it ends now, by its last three tokens or fewer.
fn repeated(text: &[u32], most: usize) -> &[u32] {
    let after = |length: usize| {
        let (before, end) = text.split_at_checked(text.len().checked_sub(length)?)?;
        let at = (0..before.len())
            .rev()
            .find(|at| text[*at..].starts_with(end))?;
        Some(&text[at + length..])
    };
    let next = (1..=3).rev().find_map(after).unwrap_or_default();
    &next[..next.len().min(most)]
}

/// Without the signs that set a formula apart from a text.
fn undelimited(text: &str) -> &str {
    let text = text.trim();
    let inside = |(open, close): (&str, &str)| {
        let inside = text.strip_prefix(open)?.strip_suffix(close)?;
        // Otherwise it is several, with words between them.
        (!inside.contains(open)).then(|| inside.trim())
    };
    let signs = [("$$", "$$"), ("\\[", "\\]"), ("\\(", "\\)"), ("$", "$")];
    signs.into_iter().find_map(inside).unwrap_or(text)
}
