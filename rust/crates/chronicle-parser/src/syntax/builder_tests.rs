//! Building a syntax: what it is compared by, and the lexing checks it runs before its grammar.

use super::{LiteralMeaning, Syntax, SyntaxBuilder, SyntaxError};
use crate::operator_form::Word;
use crate::{Keyword, test_sql as sql};
use chronicle_language::{DialectLabel, Words};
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
            .build(sql::words(), sql::name_rules(), sql::type_spellings())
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

/// The test grammar, or `base`, and what `add` declares.
fn over(
    base: &Syntax,
    add: impl FnOnce(SyntaxBuilder) -> SyntaxBuilder,
) -> Result<Syntax, SyntaxError> {
    let builder = Syntax::builder(DialectLabel::new("x"), sql::lexical()).extends(base);
    add(builder).build(sql::words(), sql::name_rules(), sql::type_spellings())
}

/// The test grammar with two literal words.
fn with_literal_words() -> Syntax {
    over(&sql::syntax(), |builder| {
        builder
            .literal_words(LiteralMeaning::Null, [Keyword::Null])
            .literal_words(LiteralMeaning::Call, [Keyword::CurrentDate])
    })
    .unwrap()
}

#[test]
fn a_literal_word_has_its_meaning_in_any_case_and_an_undeclared_one_has_none() {
    let syntax = with_literal_words();
    for (word, meaning) in [
        ("NULL", Some(LiteralMeaning::Null)),
        ("nUll", Some(LiteralMeaning::Null)),
        ("current_date", Some(LiteralMeaning::Call)),
        ("TRUE", None),
        ("nul", None),
        ("nulls", None),
        ("", None),
    ] {
        assert_eq!(syntax.literal_meaning(word), meaning, "{word}");
    }
    assert_eq!(sql::syntax().literal_meaning("NULL"), None);
}

#[test]
fn literal_words_are_inherited_added_to_and_dropped() {
    let child = over(&with_literal_words(), |builder| {
        builder
            .literal_words(LiteralMeaning::True, [Keyword::True])
            .without_literal_words([Keyword::CurrentDate])
    })
    .unwrap();
    assert_eq!(child.literal_meaning("NULL"), Some(LiteralMeaning::Null));
    assert_eq!(child.literal_meaning("TRUE"), Some(LiteralMeaning::True));
    assert_eq!(child.literal_meaning("CURRENT_DATE"), None);
}

/// A dialect may give an inherited word another meaning by dropping it first.
#[test]
fn a_dropped_word_can_be_declared_again() {
    let child = over(&with_literal_words(), |builder| {
        builder
            .literal_words(LiteralMeaning::Call, [Keyword::Null])
            .without_literal_words([Keyword::Null])
    });
    let meaning = child.unwrap().literal_meaning("NULL");
    assert_eq!(meaning, Some(LiteralMeaning::Call));
}

/// Syntaxes that read a word differently do not parse alike.
#[test]
fn syntaxes_with_other_literal_words_differ() {
    let base = with_literal_words();
    assert_eq!(over(&base, |builder| builder).unwrap(), base);
    let dropped = over(&base, |builder| {
        builder.without_literal_words([Keyword::Null])
    });
    assert_ne!(dropped.unwrap(), base);
}

#[test]
fn a_literal_word_the_dialect_does_not_declare_fails_the_build() {
    let built = over(&sql::syntax(), |builder| {
        builder.literal_words(LiteralMeaning::Null, [Word::other("NOTHING")])
    });
    assert_eq!(
        built,
        Err(SyntaxError::UndeclaredWord {
            word: Word::other("NOTHING"),
            used_by: "a literal word".to_owned(),
        })
    );
}

#[test]
fn a_literal_word_with_two_meanings_fails_the_build() {
    let conflict = Err(SyntaxError::ConflictingLiteralWord {
        word: Keyword::Null.into(),
        first: LiteralMeaning::Null,
        second: LiteralMeaning::False,
    });
    let in_one_dialect = over(&sql::syntax(), |builder| {
        builder
            .literal_words(LiteralMeaning::Null, [Keyword::Null])
            .literal_words(LiteralMeaning::False, [Keyword::Null])
    });
    assert_eq!(in_one_dialect, conflict);
    let against_its_base = over(&with_literal_words(), |builder| {
        builder.literal_words(LiteralMeaning::False, [Keyword::Null])
    });
    assert_eq!(against_its_base, conflict);
}

#[test]
fn dropping_a_literal_word_the_base_does_not_have_fails_the_build() {
    let built = over(&with_literal_words(), |builder| {
        builder.without_literal_words([Keyword::True])
    });
    assert_eq!(
        built,
        Err(SyntaxError::UnknownLiteralWord {
            word: Keyword::True.into(),
        })
    );
}

/// The text is true whether a base declared the first meaning or the dialect declared both.
#[test]
fn the_message_for_two_meanings_does_not_claim_there_is_a_base() {
    let error = SyntaxError::ConflictingLiteralWord {
        word: Keyword::Null.into(),
        first: LiteralMeaning::Null,
        second: LiteralMeaning::False,
    };
    assert_eq!(
        error.to_string(),
        "the literal word `NULL` is declared both as the null value and as false; a word has one \
         meaning, and an inherited one must be dropped with `without_literal_words` first"
    );
}

/// The second drop of a word finds nothing to drop, though the base does have the word.
#[test]
fn dropping_a_literal_word_twice_fails_with_a_message_that_is_true() {
    let error = over(&with_literal_words(), |builder| {
        builder.without_literal_words([Keyword::Null, Keyword::Null])
    })
    .unwrap_err();
    assert_eq!(
        error,
        SyntaxError::UnknownLiteralWord {
            word: Keyword::Null.into(),
        }
    );
    assert_eq!(
        error.to_string(),
        "the literal word `NULL` cannot be dropped: it is not inherited, or it is dropped twice"
    );
}

/// A dialect has its base's literal words but its own words, so it must declare each of them.
#[test]
fn an_inherited_literal_word_the_dialect_does_not_declare_fails_the_build() {
    let nothing = || Word::other("NOTHING");
    let words = Words::builder().extends(&sql::words()).reserve([nothing()]);
    let base = Syntax::builder(DialectLabel::new("base"), sql::lexical())
        .extends(&sql::syntax())
        .literal_words(LiteralMeaning::Null, [nothing()])
        .build(
            words.build().unwrap(),
            sql::name_rules(),
            sql::type_spellings(),
        )
        .unwrap();
    assert_eq!(
        over(&base, |builder| builder),
        Err(SyntaxError::UndeclaredWord {
            word: nothing(),
            used_by: "a literal word".to_owned(),
        })
    );
}
