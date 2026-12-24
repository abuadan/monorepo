//! A dialect's words: which words are keywords, of which class, and where each may be a bare name.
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
use crate::name_places::{NamePlaces, NamePosition};
use crate::word::Word;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::{error::Error, fmt};

/// How a dialect treats one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    class: KeywordClass,
    as_name: NamePlaces,
}

/// What decides whether a keyword may stand where a name is optional: an alias without `AS`, or a
/// column's type where a column needs none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum OptionalNames {
    /// The word's class and its places: a reserved word that may be a name is still more likely what
    /// follows, such as the next clause (`FROM t LEFT JOIN`). This is what a dialect that states
    /// nothing has.
    #[default]
    ByClass,
    /// The word's places alone: the dialect says of each word whether it may stand there.
    ByPlace,
}

#[derive(PartialEq, Eq)]
struct WordData {
    /// Sorted by spelling.
    entries: Box<[(Box<str>, Entry)]>,
    optional_names: OptionalNames,
}

/// A dialect's words, validated once. Cheap to clone (it is reference counted).
#[derive(Clone, PartialEq, Eq)]
pub struct Words(Arc<WordData>);

impl Words {
    /// Start an empty word list.
    pub fn builder() -> WordsBuilder {
        WordsBuilder::default()
    }

    fn entry(&self, word: &str) -> Option<Entry> {
        let entries = &self.0.entries;
        let index = entries
            .binary_search_by(|(spelling, _)| {
                spelling
                    .bytes()
                    .cmp(word.bytes().map(|byte| byte.to_ascii_uppercase()))
            })
            .ok()?;
        entries.get(index).map(|(_, entry)| *entry)
    }

    /// How these words classify `word` (ASCII case-insensitive): `None` if it is not one of them.
    pub fn keyword_class(&self, word: &str) -> Option<KeywordClass> {
        self.entry(word).map(|entry| entry.class)
    }

    /// Whether `word`, written unquoted, may be a name at `position`. A word nobody declared may be
    /// one anywhere.
    pub fn may_be_name(&self, word: &str, position: NamePosition) -> bool {
        self.entry(word)
            .is_none_or(|entry| entry.as_name.allows(position))
    }

    /// Whether `word`, written unquoted, may be a name at `position` where no name has to stand: an
    /// alias without `AS`, or a column's type. The dialect says what decides it
    /// ([`OptionalNames`]).
    pub fn may_be_optional_name(&self, word: &str, position: NamePosition) -> bool {
        self.may_be_name(word, position)
            && match self.0.optional_names {
                OptionalNames::ByClass => self.keyword_class(word) != Some(KeywordClass::Reserved),
                OptionalNames::ByPlace => true,
            }
    }

    /// Whether `word`, written unquoted, cannot name anything. One that may only label a query's
    /// column ([`NamePosition::Label`], [`NamePosition::BareAlias`]) names nothing.
    pub fn is_reserved_as_name(&self, word: &str) -> bool {
        self.entry(word)
            .is_some_and(|entry| entry.as_name.name_nothing())
    }

    /// Whether `word` is one of these words, reserved or not.
    pub fn is_declared(&self, word: &str) -> bool {
        self.entry(word).is_some()
    }
}

impl fmt::Debug for Words {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Words({} words)", self.0.entries.len())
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
    optional_names: Option<OptionalNames>,
}

impl WordsBuilder {
    /// Start from `base`'s words.
    pub fn extends(mut self, base: &Words) -> Self {
        self.base = Some(base.clone());
        self
    }

    /// Declare `word` with its class and the places where it may be a name.
    /// [`reserve`](Self::reserve), [`non_reserved`](Self::non_reserved) and
    /// [`unreserve`](Self::unreserve) cover a word that is a name nowhere or anywhere; this states
    /// one whose two facts differ from them: Snowflake's `LIMIT`, a non-reserved keyword that still
    /// cannot be a bare name, or SQLite's `LEFT`, which names anything but a type. Snowflake
    /// states the places of its words in M20-30; until then each word there is a name anywhere or
    /// nowhere.
    pub fn word(mut self, word: impl Into<Word>, class: KeywordClass, as_name: NamePlaces) -> Self {
        self.changes
            .push((word.into(), Change::Declare(Entry { class, as_name })));
        self
    }

    /// What decides whether a keyword may stand where a name is optional ([`OptionalNames::ByClass`]
    /// if neither this nor a base states it).
    pub fn optional_names(mut self, optional_names: OptionalNames) -> Self {
        self.optional_names = Some(optional_names);
        self
    }

    /// Words that are reserved keywords and cannot be names anywhere.
    pub fn reserve<I, W>(self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.declare(words, KeywordClass::Reserved, NamePlaces::NOWHERE)
    }

    /// Words that are keywords but can still be names, anywhere.
    pub fn non_reserved<I, W>(self, words: I) -> Self
    where
        I: IntoIterator<Item = W>,
        W: Into<Word>,
    {
        self.declare(words, KeywordClass::NonReserved, NamePlaces::ANYWHERE)
    }

    /// Words of the base that may be names anywhere here. Each keeps the class the base gave it; a word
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

    fn declare<I, W>(mut self, words: I, class: KeywordClass, as_name: NamePlaces) -> Self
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
            .flat_map(|base| base.0.entries.iter().cloned())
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
                        entry.as_name = NamePlaces::ANYWHERE;
                    }
                }
            }
        }
        let inherited = self.base.map(|base| base.0.optional_names);
        Ok(Words(Arc::new(WordData {
            entries: words.into_iter().collect(),
            optional_names: self.optional_names.or(inherited).unwrap_or_default(),
        })))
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
