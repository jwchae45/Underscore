//! A Work ID keys a resolved paper and `local-` + the PDF's sha256 keys an unresolved one; the
//! two are disjoint by first character.

use crate::error::CoreError;

pub const PROVISIONAL_PREFIX: &str = "local-";

pub fn is_work_id(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next() == Some('W') && {
        let digits: Vec<char> = chars.collect();
        !digits.is_empty() && digits.iter().all(|c| c.is_ascii_digit())
    }
}

pub fn is_provisional(key: &str) -> bool {
    match key.strip_prefix(PROVISIONAL_PREFIX) {
        Some(hex) => hex.len() == 64 && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        None => false,
    }
}

pub fn is_valid(key: &str) -> bool {
    is_work_id(key) || is_provisional(key)
}

pub fn require_valid(key: &str) -> Result<(), CoreError> {
    if is_valid(key) {
        Ok(())
    } else {
        Err(CoreError::InvalidInput(format!(
            "{key:?} is not a paper key (a Work ID like W123 or a provisional local-<sha256>)"
        )))
    }
}

pub(crate) fn provisional(sha256: &str) -> String {
    format!("{PROVISIONAL_PREFIX}{sha256}")
}
