//! Building a syntax: what it is compared by, and the lexing checks it runs before its grammar.

use super::{Syntax, SyntaxError};
use crate::test_sql as sql;
use chronicle_language::DialectLabel;
use chronicle_lexer::{
    Escapes, LexicalConfig, StringContent, StringPrefix, StringPrefixConflict, Symbol,
    WordPrefixConflict,
};

/// The label is for showing, never for comparing (D21): two syntaxes that parse alike are equal
/// whatever they are called.
#[test]
fn syntaxes_that_parse_alike_are_equal_whatever_their_label() {
    // Hooks are equal when they are the same registration, so both stand on one base.
    let base = sql::syntax();
    let named = |label| {
        Syntax::builder(DialectLabel::new(label), sql::lexical())
            .extends(&base)
            .build(sql::words(), sql::type_spellings())
            .unwrap()
    };
    assert_eq!(named("one"), named("other"));
}

#[test]
fn a_word_prefix_that_can_never_work_fails_the_build() {
    let lexical = LexicalConfig {
        word_prefixes: vec![Symbol::Dot],
        ..sql::lexical()
    };
    assert_eq!(
        sql::named("x", lexical),
        Err(SyntaxError::InvalidWordPrefix {
            prefix: Symbol::Dot,
            conflict: WordPrefixConflict::CommonSymbol,
        })
    );
}

#[test]
fn a_string_prefix_that_cannot_be_read_fails_the_build() {
    let prefix = StringPrefix::new(
        "UE",
        StringContent::UnicodeEscapes,
        Escapes::DoubledOrBackslash,
    )
    .unwrap();
    let lexical = LexicalConfig {
        string_prefixes: vec![prefix.clone()],
        ..sql::lexical()
    };
    assert_eq!(
        sql::named("x", lexical),
        Err(SyntaxError::InvalidStringPrefix {
            prefix,
            conflict: StringPrefixConflict::UnicodeEscapesWithBackslashQuotes,
        })
    );
}
