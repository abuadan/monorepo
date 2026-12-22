//! A dialect's words: which words are keywords, of which class, and which cannot be bare names.
//!
//! Words have no common set and no built-in fallback (D82): [`Words`] holds exactly the words it
//! is given, so a dialect that declares none has none. A dialect that extends another starts from
//! that dialect's words ([`WordsBuilder::extends`]) and states its differences:
//!
//! ```
//! use chronicle_language::keywords::KeywordClass;
//! use chronicle_language::{Word, Words};
//!
//! let base = Words::builder().reserve([Word::other("QUALIFY"), Word::other("USER")]).build()?;
//! let acme = Words::builder()
//!     .extends(&base)
//!     .unreserve([Word::other("USER")])   // still a keyword, but allowed as a name
//!     .non_reserved([Word::other("GLOB")])
//!     .build()?;
//! assert_eq!(acme.keyword_class("qualify"), Some(KeywordClass::Reserved));
//! assert!(!acme.is_reserved_as_name("user"));
//! assert_eq!(acme.keyword_class("select"), None); // nobody declared it
//! # Ok::<(), chronicle_language::WordsError>(())
//! ```

use crate::keywords::KeywordClass;
use crate::word::Word;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::{error::Error, fmt};

/// Whether a word, written unquoted, may be used as a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AsName {
    /// The word cannot be a bare name: a clause or statement begins with it.
    Reserved,
    /// The word may be a bare name wherever a name is expected.
    Allowed,
}

/// How a dialect treats one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    class: KeywordClass,
    as_name: AsName,
}

/// A dialect's words, validated once. Cheap to clone (it is reference counted).
#[derive(Clone, PartialEq, Eq)]
pub struct Words(Arc<[(Box<str>, Entry)]>);

impl Words {
    /// Start an empty word list.
    pub fn builder() -> WordsBuilder {
        WordsBuilder::default()
    }

    fn entry(&self, word: &str) -> Option<Entry> {
        let index = self
            .0
            .binary_search_by(|(spelling, _)| {
                spelling
                    .bytes()
                    .cmp(word.bytes().map(|byte| byte.to_ascii_uppercase()))
            })
            .ok()?;
        self.0.get(index).map(|(_, entry)| *entry)
    }

    /// How these words classify `word` (ASCII case-insensitive): `None` if it is not one of them.
    pub fn keyword_class(&self, word: &str) -> Option<KeywordClass> {
        self.entry(word).map(|entry| entry.class)
    }

    /// Whether `word`, written unquoted, cannot be used as a name.
    pub fn is_reserved_as_name(&self, word: &str) -> bool {
        self.entry(word)
            .is_some_and(|entry| entry.as_name == AsName::Reserved)
    }

    /// Whether `word` is one of these words, reserved or not.
    pub fn is_declared(&self, word: &str) -> bool {
        self.entry(word).is_some()
    }
}

impl fmt::Debug for Words {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Words({} words)", self.0.len())
    }
}

/// One change a builder makes to a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Declare(Entry),
    /// Keep the base's class; only the word's use as a name changes.
    Unreserve,
}

/// Builds [`Words`] from a base and a list of differences.
#[must_use]
#[derive(Debug, Clone, Default)]
pub struct WordsBuilder {
    base: Option<Words>,
    changes: Vec<(Word, Change)>,
}

impl WordsBuilder {
    /// Start from `base`'s words.
    pub fn extends(mut self, base: &Words) -> Self {
        self.base = Some(base.clone());
        self
    }

    /// Declare `word` with its class and whether it may be a name. [`reserve`](Self::reserve),
    /// [`non_reserved`](Self::non_reserved) and [`unreserve`](Self::unreserve) cover the usual
    /// cases; this states a word whose two facts differ from them, such as Snowflake's `LIMIT`,
    /// a non-reserved keyword that still cannot be a bare name.
    pub fn word(mut self, word: impl Into<Word>, class: KeywordClass, as_name: AsName) -> Self {
        self.changes
            .push((word.into(), Change::Declare(Entry { class, as_name })));
        self
    }

    /// Words that are reserved keywords and cannot be names.
    pub fn reserve<I, W>(self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.declare(words, KeywordClass::Reserved, AsName::Reserved)
    }

    /// Words that are keywords but can still be used as names.
    pub fn non_reserved<I, W>(self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.declare(words, KeywordClass::NonReserved, AsName::Allowed)
    }

    /// Words of the base that may be names here. Each keeps the class the base gave it; a word
    /// the base does not have stays undeclared.
    pub fn unreserve<I, W>(mut self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.changes.extend(
            words
                .into_iter()
                .map(|word| (word.into(), Change::Unreserve)),
        );
        self
    }

    fn declare<I, W>(mut self, words: I, class: KeywordClass, as_name: AsName) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        let change = Change::Declare(Entry { class, as_name });
        self.changes
            .extend(words.into_iter().map(|word| (word.into(), change)));
        self
    }

    /// Validate the words: each is a keyword spelling, and each is listed once.
    pub fn build(self) -> Result<Words, WordsError> {
        let mut words: BTreeMap<Box<str>, Entry> = self
            .base
            .iter()
            .flat_map(|base| base.0.iter().cloned())
            .collect();
        let mut seen = BTreeSet::new();
        for (word, change) in self.changes {
            let upper = word.text().to_owned();
            if !is_valid_word(&upper) {
                return Err(WordsError::InvalidWord { word: upper });
            }
            if !seen.insert(upper.clone()) {
                return Err(WordsError::ConflictingWord { word: upper });
            }
            let upper = upper.into_boxed_str();
            match change {
                Change::Declare(entry) => {
                    words.insert(upper, entry);
                }
                Change::Unreserve => {
                    if let Some(entry) = words.get_mut(&upper) {
                        entry.as_name = AsName::Allowed;
                    }
                }
            }
        }
        Ok(Words(words.into_iter().collect()))
    }
}

/// A keyword spelling: letters, digits, `_` and `-`, starting with a letter, upper-case.
fn is_valid_word(word: &str) -> bool {
    word.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && word
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// Why words could not be built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordsError {
    /// Not a valid keyword spelling: letters, digits, `_` and `-`, starting with a letter.
    InvalidWord { word: String },
    /// Listed more than once across `reserve`, `non_reserved`, `unreserve` and `word`.
    ConflictingWord { word: String },
}

impl fmt::Display for WordsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidWord { word } => write!(
                f,
                "`{word}` is not a valid keyword spelling (letters, digits, `_` and `-`, starting with a letter)"
            ),
            Self::ConflictingWord { word } => write!(
                f,
                "`{word}` is listed more than once across reserve, non_reserved and unreserve"
            ),
        }
    }
}

impl Error for WordsError {}
