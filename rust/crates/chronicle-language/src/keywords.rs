//! The SQL:2023 keyword lists: the reserved words as the [`Keyword`] enum, generated from the
//! checked-in word list, and the non-reserved words as [`NON_RESERVED`]. They are vocabulary, not
//! a dialect's words: a dialect's [`Words`](crate::Words) say which words it has (D82), and
//! `ansi` builds its own from these lists.
//!
//! `build.rs` reads `data/keywords.txt` and defines `for_all_keywords!` in the
//! build output. This callback macro turns the source list into the enum and
//! its spelling/lookup table, keeping the data list independent from the Rust
//! representation.

macro_rules! keyword_enum {
    ([$(($spelling:literal, $variant:ident),)*]) => {
        /// ANSI SQL reserved words in Chronicle's selected baseline.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Keyword {
            $($variant,)*
        }

        impl Keyword {
            /// Every reserved word, in source-list order.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)*];

            /// The ANSI spelling represented by this keyword.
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

/// How a dialect treats a keyword spelling.
///
/// Reserved words are keywords wherever they appear; non-reserved words are keywords only in a
/// grammar position that expects them and are ordinary names elsewhere. Which class a word has is
/// each dialect's word data ([`crate::Words`]), never a built-in default (D82).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeywordClass {
    Reserved,
    NonReserved,
}
