//! Chooses the likeliest text of a line from what the network saw and from how often letters
//! follow each other in papers: a prefix beam search with a model of the letters after Witten and
//! Bell.

use super::engine::failed;
use crate::error::CoreError;
use flate2::read::ZlibDecoder;
use std::collections::{BTreeMap, HashMap};
use std::io::Read;

/// The classes that one step of the network holds possible, each with its probability. Class 0
/// stands between letters.
pub(super) type Step = Vec<(usize, f32)>;

pub(super) fn step_of(row: &[f32], likeliest: (usize, f32)) -> Step {
    let likely = row.iter().copied().enumerate();
    let step: Step = likely.filter(|(_, likely)| *likely > POSSIBLE).collect();
    if step.is_empty() {
        vec![likeliest]
    } else {
        step
    }
}

/// How many texts are followed at once.
const WIDTH: usize = 8;
/// Classes that are less likely than this at a step are left out.
const POSSIBLE: f32 = 1e-3;
/// How much the model of the letters counts next to the network, and what every letter adds, as
/// the model alone prefers short texts. Fitted on scans of other papers.
const WEIGHT: f32 = 0.25;
const EACH_LETTER: f32 = 1.8;

/// The bits of a letter in a key.
const BITS: u32 = 10;
/// Stands for a letter that the table does not have.
const UNKNOWN: u64 = (1 << BITS) - 1;
/// Stands before the first letter of a line in the table.
const START: char = '\u{2}';

/// The strings of one length that were counted, by key. Those that begin alike lie together.
struct Counted {
    keys: Vec<u64>,
    counts: Vec<u32>,
}

pub(super) struct LetterModel {
    letters: Vec<char>,
    /// The strings of one letter, of two, and so on.
    counted: Vec<Counted>,
    known: HashMap<u64, f32>,
}

impl LetterModel {
    /// The table that comes with the app.
    pub fn open() -> Result<LetterModel, CoreError> {
        LetterModel::from_bytes(include_bytes!("../../assets/ocr/letters.bin")).map_err(failed)
    }

    fn from_bytes(packed: &[u8]) -> std::io::Result<LetterModel> {
        let mut table = Vec::new();
        ZlibDecoder::new(packed).read_to_end(&mut table)?;
        let mut rest = table.as_slice();
        let letters = (0..number(&mut rest)?).map(|_| {
            let letter = char::from_u32(number(&mut rest)?);
            letter.ok_or_else(|| std::io::Error::other("not a letter"))
        });
        let letters = letters.collect::<Result<_, _>>()?;
        let mut counted = Vec::new();
        while !rest.is_empty() {
            let length = number(&mut rest)? as usize;
            let (mut keys, mut counts) = (Vec::with_capacity(length), Vec::with_capacity(length));
            let mut key = 0;
            for _ in 0..length {
                key += short_number(&mut rest)?;
                keys.push(key);
                counts.push(short_number(&mut rest)? as u32);
            }
            counted.push(Counted { keys, counts });
        }
        Ok(LetterModel {
            letters,
            counted,
            known: HashMap::new(),
        })
    }

    fn key_of(&self, letter: char) -> u64 {
        let at = self.letters.binary_search(&letter);
        at.map_or(UNKNOWN, |at| at as u64)
    }

    /// The logarithm of how likely `letter` is after `before`, which holds the keys of the letters
    /// before it, the last one lowest.
    fn log_likely(&mut self, before: u64, letter: u64) -> f32 {
        let longest = self.counted.len() as u32 - 1;
        let before = before & ((1 << (BITS * longest)) - 1);
        let asked = before << BITS | letter;
        if let Some(known) = self.known.get(&asked) {
            return *known;
        }
        let mut likely = 0.5 / self.counted[0].keys.len() as f64;
        for (length, counted) in self.counted.iter().enumerate() {
            let context = before & ((1 << (BITS * length as u32)) - 1);
            let from = counted.keys.partition_point(|key| *key < context << BITS);
            let after = &counted.keys[from..];
            let different = after.partition_point(|key| *key < (context + 1) << BITS);
            if different == 0 {
                break;
            }
            let counts = &counted.counts[from..from + different];
            let all: f64 = counts.iter().map(|count| *count as f64).sum();
            let found = after[..different].binary_search(&(context << BITS | letter));
            let count = found.map_or(0.0, |at| counts[at] as f64);
            likely = (count + different as f64 * likely) / (all + different as f64);
        }
        let likely = likely.ln() as f32;
        self.known.insert(asked, likely);
        likely
    }
}

fn number(rest: &mut &[u8]) -> std::io::Result<u32> {
    let mut bytes = [0; 4];
    rest.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

/// A number that takes as many bytes as it needs, seven bits in each, the lowest first.
fn short_number(rest: &mut &[u8]) -> std::io::Result<u64> {
    let mut number = 0;
    for shift in (0..64).step_by(7) {
        let mut byte = [0];
        rest.read_exact(&mut byte)?;
        number |= u64::from(byte[0] & 127) << shift;
        if byte[0] < 128 {
            return Ok(number);
        }
    }
    Err(std::io::Error::other("a number is too long"))
}

/// The logarithm of the sum of two probabilities that are given as logarithms.
fn sum(a: f32, b: f32) -> f32 {
    let (high, low) = (a.max(b), a.min(b));
    match low == f32::NEG_INFINITY {
        true => high,
        false => high + (low - high).exp().ln_1p(),
    }
}

/// The ways through the steps that give one text, as logarithms.
#[derive(Clone, Copy)]
struct Ways {
    to_blank: f32,
    to_letter: f32,
    /// What the model of the letters adds for the text.
    language: f32,
    /// The keys of the last letters.
    before: u64,
}

impl Ways {
    fn all(&self) -> f32 {
        sum(self.to_blank, self.to_letter)
    }

    fn rank(&self) -> f32 {
        self.all() + self.language
    }
}

/// The classes of the likeliest text.
pub(super) fn likeliest(steps: &[Step], alphabet: &[char], model: &mut LetterModel) -> Vec<usize> {
    let start = model.key_of(START);
    let before = (1..model.counted.len()).fold(0, |before, _| before << BITS | start);
    let nothing = Ways {
        to_blank: 0.0,
        to_letter: f32::NEG_INFINITY,
        language: 0.0,
        before,
    };
    let mut texts = vec![(Vec::new(), nothing)];
    for step in steps {
        let possible: Vec<(usize, f32)> = (step.iter())
            .map(|(class, likely)| (*class, likely.ln()))
            .collect();
        if let [(0, likely)] = possible[..] {
            for (_, ways) in &mut texts {
                ways.to_blank = ways.all() + likely;
                ways.to_letter = f32::NEG_INFINITY;
            }
            continue;
        }
        let mut next: BTreeMap<Vec<usize>, Ways> = BTreeMap::new();
        let mut add = |text: Vec<usize>, ways: Ways| {
            let kept = next.entry(text).or_insert(Ways {
                to_blank: f32::NEG_INFINITY,
                to_letter: f32::NEG_INFINITY,
                ..ways
            });
            kept.to_blank = sum(kept.to_blank, ways.to_blank);
            kept.to_letter = sum(kept.to_letter, ways.to_letter);
        };
        for (text, ways) in &texts {
            for &(class, likely) in &possible {
                if class == 0 {
                    let (to_blank, to_letter) = (ways.all() + likely, f32::NEG_INFINITY);
                    add(
                        text.clone(),
                        Ways {
                            to_blank,
                            to_letter,
                            ..*ways
                        },
                    );
                    continue;
                }
                let to_blank = f32::NEG_INFINITY;
                let is_same = text.last() == Some(&class);
                if is_same {
                    let to_letter = ways.to_letter + likely;
                    add(
                        text.clone(),
                        Ways {
                            to_blank,
                            to_letter,
                            ..*ways
                        },
                    );
                }
                // The same letter twice needs a step between the two.
                let from = if is_same { ways.to_blank } else { ways.all() };
                if from == f32::NEG_INFINITY {
                    continue;
                }
                let letter = model.key_of(letter_of(alphabet, class));
                let language = WEIGHT.mul_add(model.log_likely(ways.before, letter), ways.language);
                let longer = Ways {
                    to_blank,
                    to_letter: from + likely,
                    language: language + EACH_LETTER,
                    before: ways.before << BITS | letter,
                };
                add([text.as_slice(), &[class]].concat(), longer);
            }
        }
        texts = next.into_iter().collect();
        texts.sort_by(|a, b| b.1.rank().total_cmp(&a.1.rank()));
        texts.truncate(WIDTH);
    }
    texts.sort_by(|a, b| b.1.rank().total_cmp(&a.1.rank()));
    texts
        .into_iter()
        .next()
        .map_or(Vec::new(), |(text, _)| text)
}

/// The letter of a class from the second on. The space comes after those of the alphabet.
pub(super) fn letter_of(alphabet: &[char], class: usize) -> char {
    alphabet.get(class - 1).copied().unwrap_or(' ')
}

/// For each letter of a text the step where it begins on the likeliest way through the steps, and
/// how likely it is there.
pub(super) fn places(steps: &[Step], text: &[usize]) -> Vec<(usize, f32)> {
    // Before, between and after the letters there may be steps without one.
    let class_at = |state: usize| match state % 2 {
        0 => 0,
        _ => text[state / 2],
    };
    let states = 2 * text.len() + 1;
    let likely = |step: &Step, class: usize| {
        let found = step.iter().find(|(of, _)| *of == class);
        found.map_or(0.0, |(_, likely)| *likely)
    };
    let mut best = vec![f32::NEG_INFINITY; states];
    let mut came_from: Vec<Vec<usize>> = Vec::with_capacity(steps.len());
    for (at, step) in steps.iter().enumerate() {
        let mut next = vec![f32::NEG_INFINITY; states];
        let mut from = vec![0; states];
        for state in 0..states {
            let reached = match at {
                0 if state < 2 => (0.0, state),
                0 => (f32::NEG_INFINITY, state),
                _ => {
                    let skips = state >= 2 && class_at(state) != 0;
                    let skips = skips && class_at(state) != class_at(state - 2);
                    let earliest = state.saturating_sub(if skips { 2 } else { 1 });
                    let ways = (earliest..=state).map(|before| (best[before], before));
                    ways.fold(
                        (f32::NEG_INFINITY, state),
                        |a, b| if b.0 > a.0 { b } else { a },
                    )
                }
            };
            next[state] = reached.0 + likely(step, class_at(state)).ln();
            from[state] = reached.1;
        }
        best = next;
        came_from.push(from);
    }
    let mut state = match best[states - 1] >= best[states.saturating_sub(2)] {
        true => states - 1,
        false => states - 2,
    };
    let mut places = vec![(0, 0.0); text.len()];
    for at in (0..steps.len()).rev() {
        if state % 2 == 1 {
            places[state / 2] = (at, likely(&steps[at], class_at(state)));
        }
        state = came_from[at][state];
    }
    places
}
