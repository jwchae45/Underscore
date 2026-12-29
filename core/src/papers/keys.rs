//! The key each paper has now, for who still asks by the one it had before it was identified.

use std::collections::HashMap;

/// Read while something is done with a paper by its key, written while a key changes. One who
/// reads it must not call what reads it too: a change that waits in between would stop both.
#[derive(Default)]
pub(crate) struct Keys(HashMap<String, String>);

impl Keys {
    pub fn now<'a>(&'a self, paper_key: &'a str) -> &'a str {
        self.0.get(paper_key).map_or(paper_key, String::as_str)
    }

    pub fn change(&mut self, from: &str, to: &str) {
        self.0.remove(to);
        for now in self.0.values_mut().filter(|now| *now == from) {
            to.clone_into(now);
        }
        self.0.insert(from.to_owned(), to.to_owned());
    }

    /// A paper is added under a key that another one had.
    pub fn take(&mut self, paper_key: &str) {
        self.0.remove(paper_key);
    }
}
