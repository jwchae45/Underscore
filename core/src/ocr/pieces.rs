//! Divides a text into the tokens of the model for meanings that comes with the app.

use super::engine::failed;
use crate::error::CoreError;
use serde::Deserialize;
use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::path::Path;

/// Two tokens that become one. Of all in a text the one with the lowest rank goes first.
struct Merge {
    pair: (u32, u32),
    rank: u32,
    made: u32,
}

/// Holds what is asked of the tokenizer of this one model: a library for all of them keeps twenty
/// times the memory.
pub(super) struct Pieces {
    /// The tokens of one letter, by letter.
    letters: Vec<(char, u32)>,
    /// What stands for the bytes of a letter that is no token.
    bytes: Vec<u32>,
    /// By pair.
    merges: Vec<Merge>,
    /// Names such as `<eos>`, which are one token wherever they stand in a text.
    names: Vec<(String, u32)>,
    begin: u32,
    end: u32,
}

#[derive(Deserialize)]
struct File<'a> {
    added_tokens: Vec<Added>,
    #[serde(borrow)]
    model: Model<'a>,
}

#[derive(Deserialize)]
struct Added {
    id: u32,
    content: String,
}

#[derive(Deserialize)]
struct Model<'a> {
    #[serde(borrow)]
    vocab: HashMap<Text<'a>, u32>,
    #[serde(borrow)]
    merges: Vec<(Text<'a>, Text<'a>)>,
}

/// Stays in the file where nothing in it is escaped.
#[derive(Deserialize, PartialEq, Eq, Hash)]
struct Text<'a>(#[serde(borrow)] Cow<'a, str>);

impl Pieces {
    pub fn open(path: &Path) -> Result<Pieces, CoreError> {
        let file = std::fs::read(path)?;
        let File {
            added_tokens,
            model: Model { vocab, merges },
        } = serde_json::from_slice(&file).map_err(failed)?;
        let token = |text: &str| {
            let token = vocab.get(&Text(text.into())).copied();
            token.ok_or_else(|| failed(format!("there is no token {text:?}")))
        };
        let letter_of = |text: &Text| {
            let mut letters = text.0.chars();
            letters.next().filter(|_| letters.next().is_none())
        };
        let letters = vocab.iter();
        let letters = letters.filter_map(|(text, token)| Some((letter_of(text)?, *token)));
        let mut letters: Vec<_> = letters.collect();
        letters.sort_unstable();
        let bytes = (0..=u8::MAX).map(|byte| token(&format!("<0x{byte:02X}>")));
        let mut ranked = Vec::with_capacity(merges.len());
        for (rank, (left, right)) in (0..).zip(&merges) {
            ranked.push(Merge {
                pair: (token(&left.0)?, token(&right.0)?),
                rank,
                made: token(&format!("{}{}", left.0, right.0))?,
            });
        }
        ranked.sort_unstable_by_key(|merge| merge.pair);
        Ok(Pieces {
            bytes: bytes.collect::<Result<_, _>>()?,
            begin: token("<bos>")?,
            end: token("<eos>")?,
            letters,
            merges: ranked,
            names: added_tokens
                .into_iter()
                .map(|t| (t.content, t.id))
                .collect(),
        })
    }

    /// As the model is given a text, between the tokens for its begin and its end.
    pub fn whole(&self, text: &str) -> Vec<u32> {
        let mut tokens = vec![self.begin];
        tokens.extend(self.of(text));
        tokens.push(self.end);
        tokens
    }

    pub fn of(&self, mut text: &str) -> Vec<u32> {
        let mut tokens = Vec::new();
        loop {
            let names = self.names.iter();
            let found = names.filter_map(|(name, token)| Some((text.find(name)?, name, *token)));
            let Some((at, name, token)) =
                found.min_by_key(|(at, name, _)| (*at, Reverse(name.len())))
            else {
                self.merge(text, &mut tokens);
                return tokens;
            };
            self.merge(&text[..at], &mut tokens);
            tokens.push(token);
            text = &text[at + name.len()..];
        }
    }

    fn merged(&self, left: u32, right: u32) -> Option<&Merge> {
        let at = self
            .merges
            .binary_search_by_key(&(left, right), |merge| merge.pair);
        Some(&self.merges[at.ok()?])
    }

    fn merge(&self, text: &str, tokens: &mut Vec<u32>) {
        let mut parts: Vec<Part> = Vec::with_capacity(text.len());
        for letter in text.chars() {
            let letter = if letter == ' ' { '▁' } else { letter };
            match self
                .letters
                .binary_search_by_key(&letter, |(letter, _)| *letter)
            {
                Ok(at) => parts.push(Part::new(self.letters[at].1)),
                Err(_) => {
                    let mut bytes = [0; 4];
                    let bytes = letter.encode_utf8(&mut bytes).bytes();
                    parts.extend(bytes.map(|byte| Part::new(self.bytes[usize::from(byte)])));
                }
            }
        }
        let count = parts.len();
        for (at, part) in parts.iter_mut().enumerate() {
            part.before = at.checked_sub(1);
            part.after = Some(at + 1).filter(|after| *after < count);
        }
        let mut waiting = BinaryHeap::new();
        for at in 0..count {
            self.look(&mut parts, at, &mut waiting);
        }
        while let Some(Reverse((rank, at))) = waiting.pop() {
            // One of the two has become a part of another token since.
            let Some((_, made)) = parts[at].next.filter(|(now, _)| *now == rank) else {
                continue;
            };
            let Some(gone) = parts[at].after else {
                continue;
            };
            let after = parts[gone].after;
            parts[gone].next = None;
            parts[at].token = made;
            parts[at].after = after;
            if let Some(after) = after {
                parts[after].before = Some(at);
            }
            self.look(&mut parts, at, &mut waiting);
            if let Some(before) = parts[at].before {
                self.look(&mut parts, before, &mut waiting);
            }
        }
        let mut at = (count > 0).then_some(0);
        while let Some(part) = at {
            tokens.push(parts[part].token);
            at = parts[part].after;
        }
    }

    /// Notes what the part becomes with the one after it.
    fn look(&self, parts: &mut [Part], at: usize, waiting: &mut BinaryHeap<Reverse<(u32, usize)>>) {
        let after = parts[at].after.map(|after| parts[after].token);
        let merge = after.and_then(|after| self.merged(parts[at].token, after));
        parts[at].next = merge.map(|merge| (merge.rank, merge.made));
        if let Some(merge) = merge {
            waiting.push(Reverse((merge.rank, at)));
        }
    }
}

struct Part {
    token: u32,
    before: Option<usize>,
    after: Option<usize>,
    /// The rank and the result of the merge with the part after it.
    next: Option<(u32, u32)>,
}

impl Part {
    fn new(token: u32) -> Part {
        Part {
            token,
            before: None,
            after: None,
            next: None,
        }
    }
}
