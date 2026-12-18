//! Dialect configuration for Chronicle: the SQL keyword baseline and, next, dialects as data.
//!
//! This crate is what a dialect author depends on. It does not depend on the parser, so a dialect
//! crate and the parser meet only through this crate's types.
//!
//! - Operators, names and words are types: a `Form` of `Word` and `Symbol` parts, `Name` and
//!   `NodeName` checked at compile time by macros, `ClauseKey` and `LevelKey`; errors carry these
//!   instead of strings.
//! - `name_parts` is validated as 1 to 3 in `DialectBuilder::build`
//!   (`DialectError::InvalidNameParts`); an object key has no room for more or fewer.
//! - The caller chooses the dialect. Lexical options are data about token shapes; the scanner holds
//!   no dialect policy.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

#[macro_use]
mod keyword_macros {
    include!(concat!(env!("OUT_DIR"), "/keywords.rs"));
}
mod ansi_lexical;
mod dialect;
mod expectation;
pub mod extension;
pub mod hook;
#[cfg(test)]
mod hook_tests;
pub mod keywords;
pub mod names;
pub mod operator_form;
pub mod operators;
pub mod spec;
mod syntax;
pub mod type_catalog;

/// The lexical choices a dialect declares (D91), from the lexer.
pub use chronicle_lexer::config as lexical;
pub use chronicle_lexer::{
    DollarQuotes, IdentifierQuote, LexicalConfig, ParameterStyles, StringPrefix,
};
pub use dialect::{Construct, Dialect, DialectBuilder, DialectError, Fold, QuotedName};
pub use expectation::Expectation;
pub use keywords::{Keyword, KeywordClass};

#[cfg(test)]
mod tests {
    #[test]
    fn keyword_enum_uses_the_sql_2023_reserved_word_baseline() {
        assert_eq!(super::keywords::Keyword::ALL.len(), 376);
        assert_eq!(
            super::keywords::Keyword::from_word("select"),
            Some(super::keywords::Keyword::Select)
        );
        assert_eq!(super::keywords::Keyword::Select.as_str(), "SELECT");
        assert_eq!(
            super::keywords::Keyword::from_word("end-exec"),
            Some(super::keywords::Keyword::EndExec)
        );
        assert_eq!(super::keywords::Keyword::from_word("QUALIFY"), None);
    }

    #[test]
    fn keyword_implements_the_std_traits() {
        use super::keywords::{Keyword, UnknownKeyword};

        assert_eq!("select".parse::<Keyword>(), Ok(Keyword::Select));
        assert_eq!(Keyword::Select.to_string(), "SELECT");
        assert_eq!(Keyword::EndExec.to_string(), "END-EXEC");
        let spelling: &str = Keyword::Select.as_ref();
        assert_eq!(spelling, "SELECT");

        let error = "frobnicate".parse::<Keyword>().unwrap_err();
        assert_eq!(
            error,
            UnknownKeyword {
                input: "frobnicate".to_owned()
            }
        );
        assert_eq!(
            error.to_string(),
            "`frobnicate` is not an SQL reserved word"
        );
        fn assert_error<E: std::error::Error + Send + Sync + 'static>() {}
        assert_error::<UnknownKeyword>();

        assert_eq!(Keyword::iter().count(), Keyword::ALL.len());
        for keyword in Keyword::iter() {
            assert_eq!(keyword.to_string().parse::<Keyword>(), Ok(keyword));
        }
    }

    #[test]
    fn keyword_classes_distinguish_reserved_and_non_reserved_words() {
        use super::keywords::{KeywordClass, NON_RESERVED, classify};

        assert_eq!(classify("select"), Some(KeywordClass::Reserved));
        assert_eq!(classify("JSON"), Some(KeywordClass::Reserved));
        assert_eq!(classify("absolute"), Some(KeywordClass::NonReserved));
        assert_eq!(classify("LIMIT"), Some(KeywordClass::NonReserved));
        // Dialect words and unknown words are not ANSI keywords.
        assert_eq!(classify("qualify"), None);
        assert_eq!(classify("frobnicate"), None);
        // The two lists are disjoint and sorted, so a word has one class.
        assert!(NON_RESERVED.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(
            NON_RESERVED
                .iter()
                .all(|word| super::keywords::Keyword::from_word(word).is_none())
        );
        assert_eq!(NON_RESERVED.len(), 330);
    }
}
