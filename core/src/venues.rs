//! The conferences and journals that go by a short name.

use crate::references::ReferenceKind;

/// Each with the names that stand for it once what changes from year to year is taken away.
const KNOWN: [(&str, ReferenceKind, &[&str]); 33] = [
    ("AAAI", ReferenceKind::Conference, &["aaai conference on artificial intelligence"]),
    (
        "ACL",
        ReferenceKind::Conference,
        &[
            "meeting of the association for computational linguistics",
            "meeting of the acl",
            "conference association for computational linguistics meeting",
        ],
    ),
    (
        "ACL Findings",
        ReferenceKind::Conference,
        &[
            "findings of the association for computational linguistics",
            "findings of the association for computational linguistics acl",
        ],
    ),
    ("AISTATS", ReferenceKind::Conference, &["international conference on artificial intelligence and statistics"]),
    ("CHI", ReferenceKind::Conference, &["chi conference on human factors in computing systems"]),
    ("COLING", ReferenceKind::Conference, &["international conference on computational linguistics"]),
    ("COLT", ReferenceKind::Conference, &["conference on learning theory"]),
    ("CoNLL", ReferenceKind::Conference, &["conference on computational natural language learning"]),
    ("CoRL", ReferenceKind::Conference, &["conference on robot learning"]),
    (
        "CVPR",
        ReferenceKind::Conference,
        &[
            "ieee conference on computer vision and pattern recognition",
            "ieee cvf conference on computer vision and pattern recognition",
            "ieee computer society conference on computer vision and pattern recognition",
            "conference on computer vision and pattern recognition",
        ],
    ),
    ("EACL", ReferenceKind::Conference, &["conference of the european chapter of the association for computational linguistics"]),
    ("ECCV", ReferenceKind::Conference, &["european conference on computer vision"]),
    (
        "EMNLP",
        ReferenceKind::Conference,
        &[
            "conference on empirical methods in natural language processing",
            "empirical methods in natural language processing",
        ],
    ),
    ("EMNLP Findings", ReferenceKind::Conference, &["findings of the association for computational linguistics emnlp"]),
    (
        "FAccT",
        ReferenceKind::Conference,
        &[
            "conference on fairness accountability and transparency",
            "acm conference on fairness accountability and transparency",
        ],
    ),
    (
        "ICCV",
        ReferenceKind::Conference,
        &[
            "ieee international conference on computer vision",
            "ieee cvf international conference on computer vision",
        ],
    ),
    ("ICLR", ReferenceKind::Conference, &["international conference on learning representations"]),
    ("ICML", ReferenceKind::Conference, &["international conference on machine learning"]),
    (
        "ICRA",
        ReferenceKind::Conference,
        &[
            "ieee international conference on robotics and automation",
            "international conference on robotics and automation",
        ],
    ),
    ("IJCV", ReferenceKind::Journal, &["international journal of computer vision"]),
    ("IJCAI", ReferenceKind::Conference, &["international joint conference on artificial intelligence"]),
    ("IROS", ReferenceKind::Conference, &["ieee rsj international conference on intelligent robots and systems"]),
    ("JMLR", ReferenceKind::Journal, &["journal of machine learning research"]),
    ("MLSys", ReferenceKind::Conference, &["machine learning and systems", "conference on machine learning and systems"]),
    (
        "NAACL",
        ReferenceKind::Conference,
        &[
            "conference of the north american chapter of the association for computational linguistics",
            "conference of the north american chapter of the association for computational linguistics human language technologies",
        ],
    ),
    (
        "NeurIPS",
        ReferenceKind::Conference,
        &["advances in neural information processing systems", "conference on neural information processing systems", "neural information processing systems", "nips"],
    ),
    (
        "NSDI",
        ReferenceKind::Conference,
        &[
            "networked systems design and implementation",
            "usenix symposium on networked systems design and implementation",
        ],
    ),
    (
        "OSDI",
        ReferenceKind::Conference,
        &[
            "operating systems design and implementation",
            "usenix symposium on operating systems design and implementation",
        ],
    ),
    ("RSS", ReferenceKind::Conference, &["robotics science and systems"]),
    ("TACL", ReferenceKind::Journal, &["transactions of the association for computational linguistics"]),
    ("TMLR", ReferenceKind::Journal, &["transactions on machine learning research"]),
    ("TNNLS", ReferenceKind::Journal, &["ieee transactions on neural networks and learning systems"]),
    ("UAI", ReferenceKind::Conference, &["conference on uncertainty in artificial intelligence", "uncertainty in artificial intelligence"]),
];

fn is_year(word: &str) -> bool {
    word.len() == 4
        && (word.starts_with("19") || word.starts_with("20"))
        && word.bytes().all(|b| b.is_ascii_digit())
}

fn is_ordinal(word: &str) -> bool {
    let last = word.rsplit('-').next().unwrap_or_default();
    let suffix = last.trim_start_matches(|c: char| c.is_ascii_digit());
    ["first", "second", "third"].contains(&last)
        || last.ends_with("th")
        || suffix.len() < last.len() && ["st", "nd", "rd"].contains(&suffix)
}

/// A name without its year, its number and what stands in brackets.
fn lasting(venue: &str) -> String {
    // OpenAlex writes "Proceedings - X/Proceedings - X/Proceedings" for some.
    let venue = venue.split("/Proceedings").next().unwrap_or_default();
    let mut bare = String::new();
    let mut depth = 0;
    for c in venue.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ if depth > 0 => {}
            _ if c.is_alphanumeric() || c == '-' => bare.extend(c.to_lowercase()),
            _ => bare.push(' '),
        }
    }
    let words: Vec<&str> = bare.split_whitespace().filter(|w| *w != "-").collect();
    let mut words = words.as_slice();
    loop {
        words = match words {
            ["proceedings" | "proc", "of", rest @ ..] | ["proceedings", rest @ ..] => rest,
            ["the" | "in" | "annual", rest @ ..] => rest,
            // "Thirty second", as also printed without its hyphen.
            [tens, "first" | "second" | "third", rest @ ..] if tens.ends_with("ty") => rest,
            [first, rest @ ..] if is_year(first) || is_ordinal(first) => rest,
            [rest @ .., last] if is_year(last) => rest,
            _ => break,
        };
    }
    words.join(" ")
}

/// The name in capitals that is printed in brackets after the whole one.
fn bracketed(venue: &str) -> Option<&str> {
    venue.split('(').skip(1).find_map(|part| {
        let (name, _) = part.split_once(')')?;
        let is_name = name.starts_with(|c: char| c.is_ascii_uppercase())
            && name.chars().filter(char::is_ascii_uppercase).count() > 1
            && name
                .chars()
                .all(|c| c.is_ascii_alphabetic() || c == '&' || c == '-');
        is_name.then_some(name)
    })
}

fn known(venue: &str) -> Option<(&'static str, ReferenceKind)> {
    let find = |name: &str| {
        let is_it =
            |short: &str, names: &[&str]| names.contains(&name) || short.eq_ignore_ascii_case(name);
        let own = KNOWN.iter().find(|(short, _, names)| is_it(short, names));
        own.map(|(short, kind, _)| (*short, *kind))
    };
    find(&lasting(venue)).or_else(|| find(&bracketed(venue)?.to_lowercase()))
}

/// The short names that begin with a text, in any case.
pub(crate) fn short_names(typed: &str) -> impl Iterator<Item = &'static str> + '_ {
    let begins = |short: &&str| {
        short.get(..typed.len()).is_some_and(|start| start.eq_ignore_ascii_case(typed))
    };
    KNOWN.iter().map(|(short, ..)| *short).filter(begins)
}

/// The short name of a known venue and all its whole ones.
pub(crate) fn names_of(venue: &str) -> Option<(&'static str, &'static [&'static str])> {
    let (known, _) = known(venue)?;
    KNOWN.iter().find(|(short, ..)| *short == known).map(|(short, _, names)| (*short, *names))
}

/// A venue without the year written after it, as in "ICLR 2024", and that year.
pub(crate) fn without_year(venue: &str) -> (&str, Option<i32>) {
    match venue.trim().rsplit_once(char::is_whitespace) {
        Some((name, year)) if is_year(year) => (name.trim_end(), year.parse().ok()),
        _ => (venue.trim(), None),
    }
}

/// None when the name is not a known one.
pub(crate) fn kind_of(venue: &str) -> Option<ReferenceKind> {
    known(venue).map(|(_, kind)| kind)
}

/// The short name when it is known or printed in brackets.
pub(crate) fn short_name(venue: &str) -> Option<String> {
    let known = known(venue).map(|(short, _)| short);
    known.or_else(|| bracketed(venue)).map(str::to_owned)
}
