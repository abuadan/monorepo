//! A word of SQL as a type: a [`Keyword`] of SQL:2023, or a word a dialect adds (`GLOB`).

use crate::keywords::Keyword;

/// A word: of an operator, a rule, a type spelling or a dialect's word list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Word {
    /// A reserved word of SQL:2023.
    Keyword(Keyword),
    /// A word a dialect adds, such as `GLOB`, stored upper-case.
    Other(Box<str>),
}

impl Word {
    /// A dialect's own word. A word that is an SQL:2023 reserved word is read as that keyword, so
    /// `Word::other("is")` and `Keyword::Is` are the same word.
    pub fn other(text: &str) -> Self {
        text.parse::<Keyword>().map_or_else(
            |_| Self::Other(text.to_ascii_uppercase().into()),
            Self::Keyword,
        )
    }

    /// The word as written, upper-case.
    pub fn text(&self) -> &str {
        match self {
            Self::Keyword(keyword) => keyword.as_str(),
            Self::Other(text) => text,
        }
    }
}

impl From<Keyword> for Word {
    fn from(keyword: Keyword) -> Self {
        Self::Keyword(keyword)
    }
}

impl PartialOrd for Word {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Word {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.text().cmp(other.text())
    }
}
