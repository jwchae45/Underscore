//! Finds the words in which two readings of a line differ.

use super::engine::Letter;
use std::ops::Range;

/// The letters of each word.
fn words(letters: &[Letter]) -> Vec<Range<usize>> {
    let mut words: Vec<Range<usize>> = Vec::new();
    for (at, letter) in letters.iter().enumerate() {
        match words.last_mut() {
            _ if letter.0 == ' ' => {}
            Some(word) if word.end == at => word.end += 1,
            _ => words.push(at..at + 1),
        }
    }
    words
}

/// The runs of whole words that differ, as the letters in `a` and in `b`. Between them is the
/// longest sequence of words that both have.
pub(super) fn different_words(a: &[Letter], b: &[Letter]) -> Vec<(Range<usize>, Range<usize>)> {
    let (in_a, in_b) = (words(a), words(b));
    let is_same = |i: usize, j: usize| {
        let letters = a[in_a[i].clone()].iter().map(|letter| letter.0);
        letters.eq(b[in_b[j].clone()].iter().map(|letter| letter.0))
    };
    // How many words the rest from a word of each on has in common.
    let mut common = vec![vec![0; in_b.len() + 1]; in_a.len() + 1];
    for i in (0..in_a.len()).rev() {
        for j in (0..in_b.len()).rev() {
            common[i][j] = match is_same(i, j) {
                true => common[i + 1][j + 1] + 1,
                false => common[i + 1][j].max(common[i][j + 1]),
            };
        }
    }
    let mut runs: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    let (mut from_i, mut from_j) = (0, 0);
    loop {
        let is_end = i == in_a.len() && j == in_b.len();
        if is_end || (i < in_a.len() && j < in_b.len() && is_same(i, j)) {
            if from_i < i || from_j < j {
                runs.push((from_i..i, from_j..j));
            }
            if is_end {
                break;
            }
            (i, j) = (i + 1, j + 1);
            (from_i, from_j) = (i, j);
        } else if j == in_b.len() || (i < in_a.len() && common[i + 1][j] >= common[i][j + 1]) {
            i += 1;
        } else {
            j += 1;
        }
    }
    let mut whole: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    for (mut of_a, mut of_b) in runs {
        // A word that only one of them has is taken with the one next to it, which both have.
        if of_a.is_empty() || of_b.is_empty() {
            if of_a.start > 0 && of_b.start > 0 {
                (of_a.start, of_b.start) = (of_a.start - 1, of_b.start - 1);
            } else if of_a.end < in_a.len() && of_b.end < in_b.len() {
                (of_a.end, of_b.end) = (of_a.end + 1, of_b.end + 1);
            }
        }
        match whole.last_mut() {
            Some(last) if last.0.end > of_a.start => {
                (last.0.end, last.1.end) = (of_a.end, of_b.end)
            }
            _ => whole.push((of_a, of_b)),
        }
    }
    let letters = |words: &[Range<usize>], run: Range<usize>| match run.is_empty() {
        true => 0..0,
        false => words[run.start].start..words[run.end - 1].end,
    };
    let whole = whole.into_iter();
    whole
        .map(|(of_a, of_b)| (letters(&in_a, of_a), letters(&in_b, of_b)))
        .collect()
}
