//! Building a syntax: what it is compared by, and the lexing checks it runs before its grammar.

use super::{Syntax, SyntaxError};
use crate::ansi;
use chronicle_language::DialectLabel;
use chronicle_lexer::{
    Escapes, LexicalConfig, StringContent, StringPrefix, StringPrefixConflict, Symbol,
    WordPrefixConflict,
};

fn ansi_named(label: &str, lexical: LexicalConfig) -> Result<Syntax, SyntaxError> {
    Syntax::builder(DialectLabel::new(label), lexical)
        .ansi_grammar()
        .build(ansi::words(), ansi::type_spellings())
}

/// The label is for showing, never for comparing (D21): two syntaxes that parse alike are equal
/// whatever they are called.
#[test]
fn syntaxes_that_parse_alike_are_equal_whatever_their_label() {
    assert_eq!(
        ansi_named("ansi", ansi::lexical()).unwrap(),
        ansi_named("acme", ansi::lexical()).unwrap()
    );
}

#[test]
fn a_word_prefix_that_can_never_work_fails_the_build() {
    let lexical = LexicalConfig {
        word_prefixes: vec![Symbol::Dot],
        ..ansi::lexical()
    };
    assert_eq!(
        ansi_named("x", lexical),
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
        ..ansi::lexical()
    };
    assert_eq!(
        ansi_named("x", lexical),
        Err(SyntaxError::InvalidStringPrefix {
            prefix,
            conflict: StringPrefixConflict::UnicodeEscapesWithBackslashQuotes,
        })
    );
}
