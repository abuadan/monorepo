//! The words and symbols whose meaning lowering knows, as types: it compares these, never text.

use std::fmt;

use chronicle_language::Keyword;
use chronicle_lexer::Symbol;

/// Declares [`KnownWord`] with its spellings.
macro_rules! known_words {
    ($($Word:ident = $text:literal,)*) => {
        /// A word the AST has a place for that is no reserved word of SQL:2023, so no [`Keyword`].
        /// Whether a dialect has it, and what may stand there, is the dialect's own data (D82).
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum KnownWord {
            $(#[doc = concat!("`", $text, "`")] $Word,)*
        }

        impl KnownWord {
            const ALL: &'static [Self] = &[$(Self::$Word,)*];

            /// How the word is written, in upper case.
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$Word => $text,)*
                }
            }
        }
    };
}

known_words! {
    Add = "ADD",
    Cascade = "CASCADE",
    Data = "DATA",
    First = "FIRST",
    Following = "FOLLOWING",
    If = "IF",
    Index = "INDEX",
    Key = "KEY",
    Last = "LAST",
    Limit = "LIMIT",
    Matched = "MATCHED",
    Materialized = "MATERIALIZED",
    Next = "NEXT",
    Nulls = "NULLS",
    Preceding = "PRECEDING",
    Rename = "RENAME",
    Replace = "REPLACE",
    Restrict = "RESTRICT",
    Returning = "RETURNING",
    Schema = "SCHEMA",
    Source = "SOURCE",
    Struct = "STRUCT",
    Target = "TARGET",
    Temp = "TEMP",
    Temporary = "TEMPORARY",
    Ties = "TIES",
    Type = "TYPE",
    Unbounded = "UNBOUNDED",
    View = "VIEW",
}

/// A word or a symbol that lowering looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KnownToken {
    /// A reserved word of SQL:2023.
    Keyword(Keyword),
    /// Any other word.
    Word(KnownWord),
    /// A symbol, such as `(`.
    Symbol(&'static Symbol),
}

impl KnownToken {
    /// How the token is written, a word in upper case.
    pub fn text(self) -> &'static str {
        match self {
            Self::Keyword(keyword) => keyword.as_str(),
            Self::Word(word) => word.as_str(),
            Self::Symbol(symbol) => symbol.text(),
        }
    }

    /// The word written `text`, in any case; `None` for a word lowering gives no meaning.
    pub(crate) fn word(text: &str) -> Option<Self> {
        let known = || {
            let mut words = KnownWord::ALL.iter();
            words.find(|word| word.as_str().eq_ignore_ascii_case(text))
        };
        Keyword::from_word(text)
            .map(Self::Keyword)
            .or_else(|| known().map(|word| Self::Word(*word)))
    }
}

impl fmt::Display for KnownToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

impl From<Keyword> for KnownToken {
    fn from(keyword: Keyword) -> Self {
        Self::Keyword(keyword)
    }
}

impl From<KnownWord> for KnownToken {
    fn from(word: KnownWord) -> Self {
        Self::Word(word)
    }
}

impl From<&'static Symbol> for KnownToken {
    fn from(symbol: &'static Symbol) -> Self {
        Self::Symbol(symbol)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_known_in_any_case_and_has_one_spelling() {
        for &word in KnownWord::ALL {
            let text = word.as_str();
            assert_eq!(Keyword::from_word(text), None, "{text} is a `Keyword`");
            assert_eq!(text, text.to_ascii_uppercase());
            let lower = text.to_ascii_lowercase();
            assert_eq!(KnownToken::word(&lower), Some(KnownToken::Word(word)));
        }
        assert_eq!(KnownToken::word("select"), Some(Keyword::Select.into()));
        assert_eq!(KnownToken::word("\"select\""), None);
        assert_eq!(KnownToken::word("QUALIFY"), None);
    }
}
