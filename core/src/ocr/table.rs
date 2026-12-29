//! The vectors of the tokens of a model that was converted without them.

use super::engine::failed;
use crate::error::{io_at, CoreError};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The kinds, as ONNX Runtime GenAI names them, that use one table for the tokens they read and for
/// those they write, and that multiply what they read by the root of the length of a vector.
pub(super) const TIED: [&str; 2] = ["gemma3", "gemma3_text"];

/// What a weight is taken away from in eight bits.
const MIDDLE: f32 = 128.0;
const FLOAT: usize = 4;

/// Where the last step of a model, which compares its result with each token, has its weights.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Head {
    /// Beside the model.
    file: String,
    weights: u64,
    scales: u64,
    pub tokens: usize,
    /// How long a vector is.
    pub length: usize,
    /// How many numbers have one scale.
    block: usize,
}

impl Head {
    /// Fails when the model does not end in such a step, or has its weights in another precision.
    pub fn of(model: &[u8]) -> Result<Head, CoreError> {
        let head = read(model).ok_or_else(|| failed("the last step of the model has no table"))?;
        Ok(head)
    }
}

pub(super) struct Table {
    head: Head,
    path: PathBuf,
    file: File,
}

impl Table {
    pub fn open(model: &Path) -> Result<Table, CoreError> {
        let head = Head::of(&std::fs::read(model).map_err(|e| io_at(model, e))?)?;
        let path = model.with_file_name(&head.file);
        let file = File::open(&path).map_err(|e| io_at(&path, e))?;
        Ok(Table { head, path, file })
    }

    pub fn length(&self) -> usize {
        self.head.length
    }

    /// One after the other.
    pub fn vectors(&mut self, tokens: &[u32]) -> Result<Vec<f32>, CoreError> {
        let Head {
            weights,
            scales,
            length,
            block,
            ..
        } = self.head;
        let root = (length as f32).sqrt();
        let mut all = Vec::with_capacity(tokens.len() * length);
        for token in tokens {
            let token = *token as usize;
            if token >= self.head.tokens {
                return Err(failed(format!("the model has no token {token}")));
            }
            let blocks = length / block;
            let sizes = self.read(scales + (token * blocks * FLOAT) as u64, blocks * FLOAT)?;
            let row = self.read(weights + (token * length) as u64, length)?;
            for (row, size) in row.chunks(block).zip(sizes.chunks_exact(FLOAT)) {
                let size = f32::from_le_bytes([size[0], size[1], size[2], size[3]]) * root;
                all.extend(row.iter().map(|weight| (f32::from(*weight) - MIDDLE) * size));
            }
        }
        Ok(all)
    }

    fn read(&mut self, from: u64, length: usize) -> Result<Vec<u8>, CoreError> {
        let mut bytes = vec![0; length];
        let read = self.file.seek(SeekFrom::Start(from));
        read.and_then(|_| self.file.read_exact(&mut bytes))
            .map_err(|e| io_at(&self.path, e))?;
        Ok(bytes)
    }
}

/// A field of a message in the format of Protocol Buffers.
enum Value<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    fn number(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let (byte, rest) = self.0.split_first()?;
            self.0 = rest;
            number |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(number);
            }
        }
        None
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = (u64, Value<'a>);

    /// Ends at what cannot be read.
    fn next(&mut self) -> Option<Self::Item> {
        let key = self.number()?;
        let length = match key & 7 {
            0 => return Some((key >> 3, Value::Number(self.number()?))),
            1 => 8,
            2 => usize::try_from(self.number()?).ok()?,
            5 => 4,
            _ => return None,
        };
        let (value, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some((key >> 3, Value::Bytes(value)))
    }
}

fn parts(message: &[u8], field: u64) -> impl Iterator<Item = &[u8]> {
    Fields(message).filter_map(move |(number, value)| match value {
        Value::Bytes(bytes) if number == field => Some(bytes),
        _ => None,
    })
}

fn text(message: &[u8], field: u64) -> Option<&str> {
    std::str::from_utf8(parts(message, field).next()?).ok()
}

fn read(model: &[u8]) -> Option<Head> {
    // The numbers of the fields are those of `onnx.proto`.
    let graph = parts(model, 7).next()?;
    let outputs = parts(graph, 12).find_map(|output| text(output, 1).filter(|n| *n == "logits"))?;
    let last = parts(graph, 1).find(|node| text(node, 2) == Some(outputs))?;
    if text(last, 4)? != "MatMulNBits" {
        return None;
    }
    let numbers: HashMap<&str, u64> = parts(last, 5)
        .filter_map(|attribute| {
            let number = Fields(attribute).find_map(|(field, value)| match value {
                Value::Number(number) if field == 3 => Some(number),
                _ => None,
            });
            Some((text(attribute, 1)?, number?))
        })
        .collect();
    let number = |name: &str| usize::try_from(*numbers.get(name)?).ok();
    let inputs: Vec<&[u8]> = parts(last, 1).collect();
    // A fourth would be another middle for each block.
    let [_, weights, scales] = inputs[..] else {
        return None;
    };
    if number("bits")? != 8 {
        return None;
    }
    let place = |name: &[u8]| {
        let tensor = parts(graph, 5).find(|tensor| parts(tensor, 8).next() == Some(name))?;
        let about: HashMap<&str, &str> = parts(tensor, 13)
            .filter_map(|entry| Some((text(entry, 1)?, text(entry, 2)?)))
            .collect();
        let offset = about.get("offset").map_or(Some(0), |at| at.parse().ok())?;
        Some(((*about.get("location")?).to_owned(), offset))
    };
    let (file, weights) = place(weights)?;
    let (same, scales) = place(scales)?;
    let head = Head {
        weights,
        scales,
        tokens: number("N")?,
        length: number("K")?,
        block: number("block_size")?,
        file,
    };
    let is_plain = same == head.file && !head.file.contains(['/', '\\', ':']);
    (is_plain && head.block > 0 && head.length.is_multiple_of(head.block)).then_some(head)
}
