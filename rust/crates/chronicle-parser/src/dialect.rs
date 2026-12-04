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

/// Words a name can never be, because a clause or statement begins with them. A dialect adds its own
/// keywords (for example `QUALIFY`) to this set; STANDARD does not reserve them.
///
/// This is deliberately smaller than the 376-word SQL reserved list: `date`, `user` and `value` are
/// reserved there but are accepted as names here. W9a replaces this list with a per-dialect word table.
const STRUCTURAL: &[&str] = &[
    "ALL",
    "ALTER",
    "AS",
    "CREATE",
    "DELETE",
    "DISTINCT",
    "DROP",
    "EXCEPT",
    "FROM",
    "GROUP",
    "HAVING",
    "INSERT",
    "INTERSECT",
    "INTO",
    "JOIN",
    "LIMIT",
    "ON",
    "ORDER",
    "RECURSIVE",
    "SELECT",
    "SET",
    "UNION",
    "UPDATE",
    "USING",
    "VALUES",
    "WHERE",
    "WITH",
];

impl Dialect {
    /// Whether `word` (an unquoted word) may not be used as a name in this dialect.
    pub(crate) fn is_reserved_as_name(self, word: &str) -> bool {
        STRUCTURAL
            .iter()
            .chain(self.additional_keywords)
            .any(|reserved| word.eq_ignore_ascii_case(reserved))
    }
}
