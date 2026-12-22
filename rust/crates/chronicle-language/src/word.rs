//! A word of SQL as a type: a [`Keyword`] of SQL:2023, or a word a dialect adds (`GLOB`).

use crate::keywords::Keyword;
use std::borrow::Cow;

/// A word: of an operator, a rule, a type spelling or a dialect's word list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Word {
    /// A reserved word of SQL:2023.
    Keyword(Keyword),
    /// A word a dialect adds, such as `GLOB`, stored upper-case.
    Other(Cow<'static, str>),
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

    /// A dialect's own word as a constant, so that a hook that looks for it builds nothing.
    ///
    /// # Panics
    /// If `text` is not an upper-case word, or is an SQL:2023 reserved word, which is a
    /// [`Keyword`]: checked while the program compiles when it is used in a constant.
    pub const fn from_static(text: &'static str) -> Self {
        let bytes = text.as_bytes();
        assert!(!bytes.is_empty(), "a word has letters");
        let mut index = 0;
        while index < bytes.len() {
            assert!(
                matches!(bytes[index], b'A'..=b'Z' | b'0'..=b'9' | b'_'),
                "a word is upper-case"
            );
            index += 1;
        }
        let mut keyword = 0;
        while keyword < Keyword::ALL.len() {
            assert!(
                !same(Keyword::ALL[keyword].as_str().as_bytes(), bytes),
                "a reserved word is a `Keyword`"
            );
            keyword += 1;
        }
        Self::Other(Cow::Borrowed(text))
    }

    /// The word as written, upper-case.
    pub fn text(&self) -> &str {
        match self {
            Self::Keyword(keyword) => keyword.as_str(),
            Self::Other(text) => text,
        }
    }
}

/// Whether two spellings are equal, in a constant.
const fn same(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut index = 0;
    while index < left.len() {
        if left[index] != right[index] {
            return false;
        }
        index += 1;
    }
    true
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

#[cfg(test)]
mod tests {
    use super::Word;

    const LIMIT: Word = Word::from_static("LIMIT");

    #[test]
    fn a_constant_word_is_the_one_built_from_text() {
        assert_eq!(LIMIT, Word::other("limit"));
        assert_eq!(LIMIT.text(), "LIMIT");
    }

    #[test]
    #[should_panic(expected = "a reserved word is a `Keyword`")]
    fn a_reserved_word_is_no_other_word() {
        let _ = Word::from_static("SELECT");
    }

    #[test]
    #[should_panic(expected = "a word is upper-case")]
    fn a_constant_word_is_upper_case() {
        let _ = Word::from_static("Limit");
    }
}
