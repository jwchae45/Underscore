//! The user's own words for the terms of translations, in a text file that other programs may
//! edit too.

use crate::error::{io_at, CoreError};
use crate::facade::Core;
use crate::papers::fs::{atomic_write, link_or_copy, same_content, same_file};
use crate::papers::Layout;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

const STAR: &str = "* ";
const BETWEEN: &str = " = ";

/// A line of the file, `english = korean`, with a star before it when the user marked it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    pub english: String,
    /// `english (sound)` for a term that stays English in a translation.
    pub korean: String,
    pub is_starred: bool,
}

impl Word {
    /// How a term that stays English is said, when that stands with it.
    pub(crate) fn sound(&self) -> Option<&str> {
        let sound = self.korean.strip_prefix(self.english.as_str())?;
        sound.strip_prefix(" (")?.strip_suffix(')')
    }

    /// What a translation has for it.
    pub(crate) fn written(&self) -> &str {
        match self.sound() {
            Some(_) => &self.english,
            None => &self.korean,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Vocabulary {
    pub words: Vec<Word>,
    pub link: Option<Link>,
}

/// The file outside of the papers folder that is kept the same as the vocabulary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub path: PathBuf,
    pub state: LinkState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    Same,
    /// It was changed where the change does not reach the vocabulary: it is on another disk, or a
    /// program put a new file in its place.
    Differs,
    Missing,
}

/// A term that two vocabularies translate differently.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conflict {
    pub own: Vec<Word>,
    pub other: Vec<Word>,
}

pub struct Vocabularies<'a> {
    core: &'a Core,
}

impl Core {
    pub fn vocabulary(&self) -> Vocabularies<'_> {
        Vocabularies { core: self }
    }
}

/// Held while the files are written, and while they are read, as reading finishes a write that was
/// cut off.
static CHANGING: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    CHANGING.lock().unwrap_or_else(|p| p.into_inner())
}

impl Vocabularies<'_> {
    pub fn get(&self) -> Result<Vocabulary, CoreError> {
        let _still = alone();
        let layout = self.layout()?;
        Ok(Vocabulary {
            words: words_in(&read(&layout.vocabulary_file())?),
            link: link_of(&layout)?,
        })
    }

    /// Writes a word, in the place of `old` when there is one. Fails with `InvalidInput` when it
    /// is blank or cannot stand on one line.
    pub fn put(&self, word: Word, old: Option<&Word>) -> Result<Vocabulary, CoreError> {
        let line = line_of(&word)?;
        self.change(|lines| {
            let place = lines.iter().position(|l| word_of(l).as_ref() == old);
            match place.filter(|_| old.is_some()) {
                Some(at) => lines[at] = line,
                None if words_in(lines).contains(&word) => {}
                None => lines.push(line),
            }
            Ok(())
        })
    }

    pub fn remove(&self, word: &Word) -> Result<Vocabulary, CoreError> {
        self.change(|lines| {
            lines.retain(|line| word_of(line).as_ref() != Some(word));
            Ok(())
        })
    }

    /// Makes `path` a second name of the file of the vocabulary, or a copy on another disk, and
    /// keeps it the same from now on. Replaces what is there. How a term is said leaves the
    /// vocabulary where the list of the app says the same.
    pub fn link(&self, path: &Path) -> Result<Vocabulary, CoreError> {
        let layout = self.layout()?;
        {
            let _changing = alone();
            let own = layout.vocabulary_file();
            if same_file(&own, path) {
                return Err(CoreError::InvalidInput(
                    "This is the file of the vocabulary itself.".to_owned(),
                ));
            }
            let lines = read(&own)?;
            let short: Vec<String> = lines.iter().map(|line| without_sound(line)).collect();
            if !own.is_file() || short != lines {
                write(&own, &short)?;
            }
            if !path.is_file() || !same_content(&own, path)? {
                link_or_copy(&own, path)?;
            }
            let path = path.to_string_lossy();
            atomic_write(&layout.vocabulary_link_file(), path.as_bytes())?;
        }
        self.get()
    }

    /// The other file stays, and is no longer kept the same.
    pub fn unlink(&self) -> Result<Vocabulary, CoreError> {
        atomic_write(&self.layout()?.vocabulary_link_file(), b"")?;
        self.get()
    }

    /// The terms that the vocabulary in `path` translates differently.
    pub fn conflicts(&self, path: &Path) -> Result<Vec<Conflict>, CoreError> {
        let _still = alone();
        let own = words_in(&read(&self.layout()?.vocabulary_file())?);
        Ok(conflicts_of(&own, &words_in(&read_other(path)?)))
    }

    /// Adds the words of the vocabulary in `path`. `decided` has the words to keep for each
    /// conflict. Fails with `InvalidInput` when a conflict has none.
    pub fn take(&self, path: &Path, decided: &[Word]) -> Result<Vocabulary, CoreError> {
        let layout = self.layout()?;
        let others = words_in(&read_other(path)?);
        self.change(|lines| {
            let own = words_in(lines);
            let conflicts = conflicts_of(&own, &others);
            for conflict in &conflicts {
                let term = &conflict.own[0];
                let kept = decided.iter().filter(|word| is_same_term(word, term));
                let kept = kept.map(line_of).collect::<Result<Vec<_>, _>>()?;
                if kept.is_empty() {
                    let message = format!("Nothing was chosen for {:?}.", term.english);
                    return Err(CoreError::InvalidInput(message));
                }
                let is_term = |line: &String| word_of(line).is_some_and(|w| is_same_term(&w, term));
                let at = lines.iter().position(is_term).unwrap_or(lines.len());
                lines.retain(|line| !is_term(line));
                lines.splice(at..at, kept);
            }
            for other in &others {
                let is_decided = conflicts.iter().any(|c| is_same_term(&c.own[0], other));
                if is_decided {
                    continue;
                }
                let twin = lines.iter().position(|line| {
                    word_of(line)
                        .is_some_and(|w| is_same_term(&w, other) && w.written() == other.written())
                });
                match twin {
                    Some(at) => {
                        if let Some(own) = word_of(&lines[at]) {
                            let is_starred = own.is_starred || other.is_starred;
                            lines[at] = line_of(&Word { is_starred, ..own })?;
                        }
                    }
                    None => lines.push(without_sound(&line_of(other)?)),
                }
            }
            Ok(())
        })?;
        // The differences are settled now.
        match link_of(&layout)? {
            Some(link) if same_file(&link.path, path) => self.link(path),
            _ => self.get(),
        }
    }

    pub(crate) fn words(&self) -> Result<Vec<Word>, CoreError> {
        let _still = alone();
        Ok(words_in(&read(&self.layout()?.vocabulary_file())?))
    }

    fn layout(&self) -> Result<Layout, CoreError> {
        Ok(self.core.library()?.layout.clone())
    }

    /// Lines that are no word stay as they are.
    fn change(
        &self,
        change: impl FnOnce(&mut Vec<String>) -> Result<(), CoreError>,
    ) -> Result<Vocabulary, CoreError> {
        let layout = self.layout()?;
        {
            let _changing = alone();
            let file = layout.vocabulary_file();
            let link = link_of(&layout)?.filter(|link| link.state == LinkState::Same);
            let mut lines = read(&file)?;
            change(&mut lines)?;
            write(&file, &lines)?;
            if let Some(Link { path, .. }) = link {
                if !same_content(&file, &path)? {
                    link_or_copy(&file, &path)?;
                }
            }
        }
        self.get()
    }
}

fn link_of(layout: &Layout) -> Result<Option<Link>, CoreError> {
    let file = layout.vocabulary_link_file();
    if !file.is_file() {
        return Ok(None);
    }
    let path = std::fs::read_to_string(&file).map_err(|e| io_at(&file, e))?;
    if path.is_empty() {
        return Ok(None);
    }
    let path = PathBuf::from(path);
    let own = layout.vocabulary_file();
    let state = match path.is_file() && own.is_file() {
        false => LinkState::Missing,
        true if same_content(&own, &path)? => LinkState::Same,
        true => LinkState::Differs,
    };
    Ok(Some(Link { path, state }))
}

/// Where a change stands whole before it is written into the file.
fn change_file(file: &Path) -> PathBuf {
    file.with_extension("change")
}

/// Into the same file, as a new one in its place would no longer be the one that is linked.
fn write(file: &Path, lines: &[String]) -> Result<(), CoreError> {
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    let change = change_file(file);
    atomic_write(&change, text.as_bytes())?;
    write_in_place(file, text.as_bytes())?;
    std::fs::remove_file(&change).map_err(|e| io_at(&change, e))
}

fn write_in_place(file: &Path, bytes: &[u8]) -> Result<(), CoreError> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    let opened = options.write(true).create(true).truncate(true).open(file);
    let written = opened.and_then(|mut opened| {
        opened.write_all(bytes)?;
        opened.sync_all()
    });
    written.map_err(|e| io_at(file, e))
}

fn read(file: &Path) -> Result<Vec<String>, CoreError> {
    let change = change_file(file);
    if change.is_file() {
        // The app was ended while it wrote.
        let bytes = std::fs::read(&change).map_err(|e| io_at(&change, e))?;
        write_in_place(file, &bytes)?;
        std::fs::remove_file(&change).map_err(|e| io_at(&change, e))?;
    }
    match file.is_file() {
        true => read_other(file),
        false => Ok(Vec::new()),
    }
}

fn read_other(file: &Path) -> Result<Vec<String>, CoreError> {
    let bytes = std::fs::read(file).map_err(|e| io_at(file, e))?;
    let text = String::from_utf8(bytes)
        .map_err(|_| CoreError::InvalidInput(format!("{} is no text in UTF-8.", file.display())))?;
    // Some editors on Windows begin a file with it.
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    Ok(text.lines().map(str::to_owned).collect())
}

fn words_in(lines: &[String]) -> Vec<Word> {
    lines.iter().filter_map(|line| word_of(line)).collect()
}

fn word_of(line: &str) -> Option<Word> {
    let (is_starred, line) = match line.trim().strip_prefix(STAR) {
        Some(line) => (true, line),
        None => (false, line),
    };
    let (english, korean) = line.split_once(BETWEEN)?;
    let (english, korean) = (english.trim(), korean.trim());
    let is_word = has_letters(english) && !korean.is_empty();
    is_word.then(|| Word {
        english: english.to_owned(),
        korean: korean.to_owned(),
        is_starred,
    })
}

fn has_letters(english: &str) -> bool {
    english.chars().any(char::is_alphanumeric)
}

fn line_of(word: &Word) -> Result<String, CoreError> {
    let star = if word.is_starred { STAR } else { "" };
    let (english, korean) = (word.english.trim(), word.korean.trim());
    let line = format!("{star}{english}{BETWEEN}{korean}");
    let read = word_of(&line).filter(|read| {
        let is_same = (read.english.as_str(), read.korean.as_str()) == (english, korean);
        is_same && !line.contains(['\n', '\r'])
    });
    match read {
        Some(_) => Ok(line),
        None => Err(CoreError::InvalidInput(
            "A word needs English and Korean, each on one line.".to_owned(),
        )),
    }
}

/// The line with only the English for a term that stays so, where the list of the app knows how it
/// is said.
fn without_sound(line: &str) -> String {
    let word = word_of(line).filter(|word| {
        let is_word = |listed: &Word| is_same_term(listed, word) && listed.sound() == word.sound();
        word.sound().is_some() && crate::ocr::listed_words().iter().any(is_word)
    });
    let short = word.and_then(|word| {
        let korean = word.english.clone();
        line_of(&Word { korean, ..word }).ok()
    });
    short.unwrap_or_else(|| line.to_owned())
}

fn is_same_term(a: &Word, b: &Word) -> bool {
    a.english.to_lowercase() == b.english.to_lowercase()
}

fn conflicts_of(own: &[Word], others: &[Word]) -> Vec<Conflict> {
    let mut conflicts: Vec<Conflict> = Vec::new();
    for word in own {
        let of_term = |words: &[Word]| -> Vec<Word> {
            let same = words.iter().filter(|other| is_same_term(word, other));
            same.cloned().collect()
        };
        let (own, other) = (of_term(own), of_term(others));
        let has =
            |words: &[Word], written: &str| words.iter().any(|word| word.written() == written);
        let is_known = own.iter().all(|word| has(&other, word.written()))
            && other.iter().all(|word| has(&own, word.written()));
        let is_listed = conflicts.iter().any(|c| is_same_term(&c.own[0], word));
        if !other.is_empty() && !is_known && !is_listed {
            conflicts.push(Conflict { own, other });
        }
    }
    conflicts
}
