//! The SQL standard keyword enum, generated from the checked-in word list.
//!
//! `build.rs` reads `data/keywords.txt` and defines `for_all_keywords!` in the
//! build output. This callback macro turns the source list into the enum and
//! its spelling/lookup table, keeping the data list independent from the Rust
//! representation.

macro_rules! keyword_enum {
    ([$(($spelling:literal, $variant:ident),)*]) => {
        /// SQL standard reserved words in Chronicle's selected baseline.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Keyword {
            $($variant,)*
        }

        impl Keyword {
            /// Every reserved word, in source-list order.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// The standard spelling represented by this keyword.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $spelling,)*
                }
            }

            /// Look up a reserved word without regard to ASCII letter case.
            pub fn from_word(word: &str) -> Option<Self> {
                let index = Self::ALL
                    .binary_search_by(|keyword| {
                        keyword
                            .as_str()
                            .bytes()
                            .map(|byte| byte.to_ascii_uppercase())
                            .cmp(word.bytes().map(|byte| byte.to_ascii_uppercase()))
                    })
                    .ok()?;
                Self::ALL.get(index).copied()
            }
        }
    };
}

for_all_keywords!(keyword_enum);

use std::{fmt, str::FromStr};

/// The input is not one of the reserved words in the selected baseline.
///
/// This is the one failure a caller can act on, so it is a type rather than `None`; hot paths that
/// do not need the error use [`Keyword::from_word`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownKeyword {
    pub input: String,
}

impl fmt::Display for UnknownKeyword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not an SQL reserved word", self.input)
    }
}

impl std::error::Error for UnknownKeyword {}

impl FromStr for Keyword {
    type Err = UnknownKeyword;

    /// ASCII case-insensitive, like [`Keyword::from_word`].
    fn from_str(word: &str) -> Result<Self, UnknownKeyword> {
        Self::from_word(word).ok_or_else(|| UnknownKeyword {
            input: word.to_owned(),
        })
    }
}

impl fmt::Display for Keyword {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl AsRef<str> for Keyword {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl Keyword {
    /// Every reserved word, in source-list order.
    pub fn iter() -> impl Iterator<Item = Self> {
        Self::ALL.iter().copied()
    }
}

include!(concat!(env!("OUT_DIR"), "/non_reserved.rs"));

/// How the SQL standard treats a keyword spelling.
///
/// Reserved words cannot be names without quoting; non-reserved words are keywords only in a
/// grammar position that expects them and are ordinary names elsewhere. Dialect keywords are not
/// classified here: they belong to the dialect.
// SCAFFOLD(W9a): the per-dialect word table will answer this question per dialect; until then this
// is the standard baseline it will be built from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeywordClass {
    Reserved,
    NonReserved,
}

/// The standard class of `word` (ASCII case-insensitive), or `None` if it is not a standard keyword.
pub fn classify(word: &str) -> Option<KeywordClass> {
    if Keyword::from_word(word).is_some() {
        return Some(KeywordClass::Reserved);
    }
    NON_RESERVED
        .binary_search_by(|candidate| {
            candidate
                .bytes()
                .cmp(word.bytes().map(|byte| byte.to_ascii_uppercase()))
        })
        .is_ok()
        .then_some(KeywordClass::NonReserved)
}
