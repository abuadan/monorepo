//! Frontend configuration layered over the dialect-independent raw lexer.

use crate::keywords;

/// Frontend configuration applied above the dialect-independent raw lexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dialect {
    /// Additional words treated as keywords by this parse configuration.
    pub additional_keywords: &'static [&'static str],
    /// Additional punctuation prefixes interpreted by its token-source adapter.
    pub additional_punctuation: &'static [&'static str],
}

impl Dialect {
    pub const STANDARD: Self = Self {
        additional_keywords: &[],
        additional_punctuation: &[],
    };
    pub const SNOWFLAKE_POC: Self = Self {
        additional_keywords: &["QUALIFY"],
        additional_punctuation: &["@"],
    };
}

pub(crate) fn is_keyword(word: &str, dialect: Dialect) -> bool {
    keywords::Keyword::from_word(word).is_some()
        || dialect
            .additional_keywords
            .iter()
            .any(|keyword| word.eq_ignore_ascii_case(keyword))
}
