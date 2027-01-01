//! Lets the translation model that comes with the app score only the tokens whose scores are used.

use super::engine::failed;
use crate::error::CoreError;

/// The input that says where the tokens begin that are scored, counted from the end.
pub(super) const SCORED_FROM: &str = "scored_from";
/// The values of each token after which the last layer only makes scores, and what it keeps for
/// later tokens is done.
const BEFORE_SCORES: [&str; 2] = [
    "/model/layers.31/attn/GroupQueryAttention/output_0",
    "/model/layers.31/input_layernorm/output_3",
];

/// The graph of the model with [`SCORED_FROM`]. What it computes for the scored tokens is the same.
pub(super) fn with_scored_from(mut model: Vec<u8>) -> Result<Vec<u8>, CoreError> {
    // The numbers of the fields are those of `onnx.proto`.
    let end = [
        number(1, 1),
        number(2, 7),
        number(7, i64::MAX as u64),
        bytes(8, b"scored_end"),
    ];
    let axis = [
        number(1, 1),
        number(2, 7),
        number(7, 1),
        bytes(8, b"scored_axis"),
    ];
    let shape = bytes(2, &bytes(1, &number(1, 1)));
    let kind = bytes(2, &bytes(1, &[number(1, 7), shape].concat()));
    let input = [bytes(1, SCORED_FROM.as_bytes()), kind].concat();
    let mut graph = [
        bytes(5, &end.concat()),
        bytes(5, &axis.concat()),
        bytes(11, &input),
    ]
    .concat();
    for name in BEFORE_SCORES {
        // A node stands before those that use what it makes, so this is where it is made. A name of
        // the same length leaves all other lengths in the file right.
        let all = format!("{}a", &name[..name.len() - 1]);
        let made = model
            .windows(name.len())
            .position(|part| part == name.as_bytes());
        let made = made.ok_or_else(|| failed(format!("the model has no {name}")))?;
        model[made..made + name.len()].copy_from_slice(all.as_bytes());
        let inputs = [&all, SCORED_FROM, "scored_end", "scored_axis"];
        let mut node: Vec<u8> = inputs
            .iter()
            .flat_map(|input| bytes(1, input.as_bytes()))
            .collect();
        node.extend(bytes(2, name.as_bytes()));
        node.extend(bytes(4, b"Slice"));
        graph.extend(bytes(1, &node));
    }
    // Messages that follow each other are read as one, with the lists of both.
    model.extend(bytes(7, &graph));
    Ok(model)
}

/// A field of a message in the format of Protocol Buffers.
fn number(field: u64, value: u64) -> Vec<u8> {
    [varint(field << 3), varint(value)].concat()
}

fn bytes(field: u64, value: &[u8]) -> Vec<u8> {
    [&varint(field << 3 | 2), &varint(value.len() as u64), value].concat()
}

fn varint(mut number: u64) -> Vec<u8> {
    let mut bytes = Vec::new();
    while number > 0x7f {
        bytes.push(number as u8 | 0x80);
        number >>= 7;
    }
    bytes.push(number as u8);
    bytes
}
