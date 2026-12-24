//! Unicode escapes and prefixed literals.

use super::*;

#[test]
fn a_uescape_clause_follows_a_unicode_name_or_string_in_the_tree() {
    for dialect in [ansi::dialect(), u_ampersand_only_dialect()] {
        let found = kinds_of(
            r#"SELECT U&'a!0062' UESCAPE '!', U&"c\0031" FROM U&"t!+000031" UESCAPE '!'"#,
            &dialect,
            &[
                SyntaxKind::UescapeClause,
                SyntaxKind::Name,
                SyntaxKind::NameRef,
            ],
        );
        assert_eq!(
            found,
            [
                (SyntaxKind::UescapeClause, "UESCAPE '!'".to_owned()),
                (SyntaxKind::NameRef, r#"U&"c\0031""#.to_owned()),
                (
                    SyntaxKind::NameRef,
                    r#"U&"t!+000031" UESCAPE '!'"#.to_owned()
                ),
                (SyntaxKind::UescapeClause, "UESCAPE '!'".to_owned()),
            ]
        );
    }
}

/// A dialect that declares only the `U&` prefixes, unlike `ansi`, which also declares `N` and
/// `X`: the grammar keys on the token, never on the dialect.
fn u_ampersand_only_dialect() -> Dialect {
    use chronicle_authoring::lexical::{
        Escapes, IdentifierContent, IdentifierPrefix, LexicalConfig, StringContent, StringPrefix,
    };
    let ansi = ansi::dialect().lexical().clone();
    let lexical = LexicalConfig {
        string_prefixes: vec![
            StringPrefix::new(
                "U&",
                StringContent::UnicodeEscapes(
                    chronicle_authoring::lexical::SurrogatePairs::Rejected,
                ),
                Escapes::Doubled,
            )
            .unwrap(),
        ],
        identifier_prefixes: vec![
            IdentifierPrefix::new(
                "U&",
                IdentifierContent::UnicodeEscapes(
                    chronicle_authoring::lexical::SurrogatePairs::Rejected,
                ),
            )
            .unwrap(),
        ],
        ..ansi
    };
    over_ansi("unicode", lexical).build().unwrap()
}

#[test]
fn a_bad_unicode_escape_is_one_error_at_the_escape() {
    use chronicle_authoring::ParseErrorKind;
    use chronicle_authoring::unicode::UnicodeEscapeError;
    for (source, error, at) in [
        (
            r"SELECT U&'ok\00ZZ'",
            UnicodeEscapeError::Malformed,
            r"\00ZZ",
        ),
        (
            r#"SELECT a FROM U&"\+110000""#,
            UnicodeEscapeError::NotACharacter,
            r"\+110000",
        ),
        (
            r"SELECT U&'x!' UESCAPE '!'",
            UnicodeEscapeError::Malformed,
            "!",
        ),
        (
            r"SELECT U&'x' UESCAPE '+'",
            UnicodeEscapeError::InvalidEscapeCharacter,
            "'+'",
        ),
        (
            r"SELECT U&'x' UESCAPE 'ab'",
            UnicodeEscapeError::InvalidEscapeCharacter,
            "'ab'",
        ),
    ] {
        let errors = parse(source, &ansi::dialect()).into_result().unwrap_err();
        assert_eq!(errors.iter().count(), 1, "{source}: {errors:?}");
        let first = errors.first();
        assert_eq!(
            first.kind(),
            &ParseErrorKind::InvalidUnicodeEscape { error },
            "{source}"
        );
        assert_eq!(&source[first.span()], at, "{source}");
        assert_eq!(
            first.code().to_string(),
            "chronicle::parse::invalid_unicode_escape"
        );
    }
}

/// Postgres documents the pair (4.1.2.3, "String Constants with Unicode Escapes"); the standard's
/// escapes each name a character, and a surrogate is none (D91).
#[test]
fn postgres_reads_a_surrogate_pair_as_one_character_and_ansi_does_not() {
    use chronicle_authoring::ParseErrorKind;
    use chronicle_authoring::unicode::UnicodeEscapeError;
    for source in [
        r"SELECT U&'\D83D\DE00'",
        r#"SELECT a FROM U&"\D83D\DE00""#,
        r"SELECT U&'!D83D!DE00' UESCAPE '!'",
    ] {
        let postgres = parse(source, &chronicle_dialects::postgres::dialect());
        assert!(
            postgres.errors().is_empty(),
            "{source}: {:?}",
            postgres.errors()
        );
        let ansi = parse(source, &ansi::dialect()).into_result().unwrap_err();
        assert_eq!(
            ansi.first().kind(),
            &ParseErrorKind::InvalidUnicodeEscape {
                error: UnicodeEscapeError::NotACharacter
            },
            "{source}"
        );
    }
}

#[test]
fn escapes_are_read_with_the_named_escape_character_only() {
    // With `!` as the escape, `\0041` is plain text, and `!0041` is an escape.
    for source in [
        r"SELECT U&'\0041' UESCAPE '!'",
        r"SELECT U&'!0041 !!' UESCAPE '!'",
        r"SELECT U&'a\\b'",
        "SELECT U&'a\\0062'\n  'c\\0064'",
    ] {
        assert!(
            parse(source, &ansi::dialect()).errors().is_empty(),
            "{source}"
        );
    }
}

#[test]
fn uescape_needs_a_string_after_it() {
    let errors = parse("SELECT U&'x' UESCAPE", &ansi::dialect())
        .into_result()
        .unwrap_err();
    assert_eq!(errors.first().expected(), Some(&Expectation::Literal));
}

#[test]
fn a_unicode_string_in_an_unknown_types_brackets_has_its_escapes_checked() {
    let errors = parse(r"SELECT CAST(a AS geometry(U&'\00zz'))", &ansi::dialect())
        .into_result()
        .unwrap_err();
    assert_eq!(
        errors.first().code().to_string(),
        "chronicle::parse::invalid_unicode_escape"
    );
}

#[test]
fn an_escape_error_beside_non_ascii_text_renders_without_panicking() {
    // The span ends on a character boundary, so the renderer can slice the source with it.
    let source = r"SELECT U&'\0éé'";
    let errors = parse(source, &ansi::dialect()).into_result().unwrap_err();
    let error = errors.first();
    assert_eq!(&source[error.span()], r"\0éé");
    let rendered = render_parse_error(error, "q.sql", source);
    assert!(rendered.contains("invalid Unicode escape"), "{rendered}");
}

#[test]
fn a_grammar_rule_may_use_only_a_symbol_its_dialect_lexes() {
    // `->>` is outside the common set: a rule that uses it, in a dialect that does not declare
    // it, would build and then never match, so the build fails.
    let pragma = |lexical: chronicle_authoring::lexical::LexicalConfig| {
        over_ansi("pragma", lexical)
            .reserve([Word::other("PRAGMA")])
            .statement_form(FormSpec::new(
                name!("pragma"),
                NodeRef::Private(node_name!("PragmaStatement")),
                spec::seq([
                    spec::word(Word::other("PRAGMA")),
                    spec::symbol(Symbol::LongArrow),
                    spec::literal(),
                ]),
            ))
            .build()
    };
    assert_eq!(
        pragma(ansi::dialect().lexical().clone()).err(),
        Some(DialectError::UndeclaredSymbol {
            symbol: Symbol::LongArrow,
            used_by: "pragma".to_owned(),
        })
    );
    let ansi = ansi::dialect().lexical().clone();
    let declared = chronicle_authoring::lexical::LexicalConfig {
        symbols: [ansi.symbols.clone(), vec![Symbol::LongArrow]].concat(),
        ..ansi
    };
    let dialect = pragma(declared).unwrap();
    assert!(parse("PRAGMA ->> 1", &dialect).errors().is_empty());
}

/// `ansi`'s lexing with the string prefixes `prefixes` (spelling, content, escapes) in place of its
/// own.
fn ansi_with_prefixes(
    prefixes: &[(
        &str,
        chronicle_authoring::lexical::StringContent,
        chronicle_authoring::lexical::Escapes,
    )],
) -> Dialect {
    let lexical = chronicle_authoring::lexical::LexicalConfig {
        string_prefixes: prefixes
            .iter()
            .map(|&(spelling, content, escapes)| {
                chronicle_authoring::lexical::StringPrefix::new(spelling, content, escapes).unwrap()
            })
            .collect(),
        ..ansi::dialect().lexical().clone()
    };
    over_ansi("prefixes", lexical).build().unwrap()
}

#[test]
fn a_string_is_checked_by_the_content_kind_its_prefix_declares_never_by_its_spelling() {
    use chronicle_authoring::CheckedContent;
    use chronicle_authoring::lexical::{Escapes::Doubled, StringContent};
    let dialect = ansi_with_prefixes(&[
        // `Q` is hex and `X` is plain text here: the spelling decides nothing.
        ("Q", StringContent::Hex, Doubled),
        ("X", StringContent::Text, Doubled),
        ("B", StringContent::Bits, Doubled),
    ]);
    for source in [
        "SELECT Q'0F'",
        "SELECT X'zz'",
        "SELECT B'0101'",
        "SELECT B''",
    ] {
        assert!(parse(source, &dialect).errors().is_empty(), "{source}");
    }
    for (source, at, content) in [
        ("SELECT Q'zz'", "Q'zz'", CheckedContent::Hex),
        ("SELECT Q'0F'\n'zz'", "Q'0F'\n'zz'", CheckedContent::Hex),
        ("SELECT B'0102'", "B'0102'", CheckedContent::Bits),
    ] {
        let errors = parse(source, &dialect).into_result().unwrap_err();
        assert_eq!(errors.iter().count(), 1, "{source}: {errors:?}");
        assert_eq!(
            errors.first().kind(),
            &ParseErrorKind::InvalidStringContent { content },
            "{source}"
        );
        assert_eq!(&source[errors.first().span()], at, "{source}");
        assert_eq!(
            errors.first().code().to_string(),
            "chronicle::parse::invalid_string_content"
        );
    }
}

/// `ansi`'s lexing with Unicode escapes spelled `UE`, and `U&` declared as plain text, for strings
/// and for quoted names.
fn ansi_with_unicode_spelled_ue() -> Dialect {
    use chronicle_authoring::lexical::{
        Escapes::Doubled, IdentifierContent, IdentifierPrefix, StringPrefix,
    };
    let lexical = chronicle_authoring::lexical::LexicalConfig {
        string_prefixes: vec![
            StringPrefix::new(
                "UE",
                chronicle_authoring::lexical::StringContent::UnicodeEscapes(
                    chronicle_authoring::lexical::SurrogatePairs::Rejected,
                ),
                Doubled,
            )
            .unwrap(),
            StringPrefix::new(
                "U&",
                chronicle_authoring::lexical::StringContent::Text,
                Doubled,
            )
            .unwrap(),
        ],
        identifier_prefixes: vec![
            IdentifierPrefix::new(
                "UE",
                IdentifierContent::UnicodeEscapes(
                    chronicle_authoring::lexical::SurrogatePairs::Rejected,
                ),
            )
            .unwrap(),
            IdentifierPrefix::new("U&", IdentifierContent::Text).unwrap(),
        ],
        ..ansi::dialect().lexical().clone()
    };
    over_ansi("unicode-ue", lexical).build().unwrap()
}

/// A doubled quote inside a Unicode string is one quote, and the character after it is read as
/// usual. The prefix declares doubled quotes only: with backslash quotes it cannot be created (M20-26).
#[test]
fn a_doubled_quote_in_a_unicode_string_decodes_to_one_quote() {
    let dialect = ansi_with_unicode_spelled_ue();
    for (literal, escape, value) in [
        ("UE'it''s!0061'", '!', "it'sa"),
        ("UE'it''s'", '\\', "it's"),
    ] {
        let token = chronicle_authoring::Lexer::new(
            SourceText::try_from(literal).unwrap(),
            dialect.checked_lexical(),
        )
        .next()
        .unwrap();
        assert_eq!(token.kind(), TokenKind::String, "{literal}");
        let decoded = chronicle_authoring::unicode::UnicodeLiteral::string(
            literal,
            token.shape(),
            dialect.lexical(),
        )
        .unwrap()
        .decode(escape)
        .unwrap();
        assert_eq!(decoded, value, "{literal}");
    }
    let source = "SELECT UE'it''s!0061' UESCAPE '!'";
    let parsed = parse(source, &dialect);
    assert!(
        parsed.errors().is_empty(),
        "{source}: {:?}",
        parsed.errors()
    );
}

#[test]
fn unicode_escapes_are_read_by_the_declared_content_kind_never_by_the_prefix_spelling() {
    let dialect = ansi_with_unicode_spelled_ue();
    for source in [
        r"SELECT UE'\0061'",
        r"SELECT ue'!0061' UESCAPE '!'",
        r#"SELECT a FROM UE"d\0061t\+000061""#,
        "SELECT UE'\\0061'\n  '\\0062'",
        // `U&` is plain text here: what follows is not an escape, and no `UESCAPE` may follow.
        r"SELECT U&'\00zz'",
        r#"SELECT a FROM U&"\00zz""#,
    ] {
        let parsed = parse(source, &dialect);
        assert!(
            parsed.errors().is_empty(),
            "{source}: {:?}",
            parsed.errors()
        );
    }
    for (source, at) in [
        (r"SELECT UE'ok\00zz'", r"\00zz"),
        (r#"SELECT a FROM UE"\00zz""#, r"\00zz"),
        // A continued string: the bad escape is in the second part.
        ("SELECT UE'a'\n  '\\00zz'", r"\00zz"),
    ] {
        let errors = parse(source, &dialect).into_result().unwrap_err();
        assert_eq!(errors.iter().count(), 1, "{source}: {errors:?}");
        assert_eq!(
            errors.first().kind(),
            &ParseErrorKind::InvalidUnicodeEscape {
                error: chronicle_authoring::unicode::UnicodeEscapeError::Malformed
            },
            "{source}"
        );
        assert_eq!(&source[errors.first().span()], at, "{source}");
    }
    let errors = parse(r"SELECT U&'a' UESCAPE '!'", &dialect)
        .into_result()
        .unwrap_err();
    assert!(
        matches!(
            errors.first().kind(),
            ParseErrorKind::UnexpectedToken { .. }
        ),
        "{errors:?}"
    );
}

#[test]
fn a_length_is_the_large_object_size_and_no_value() {
    let dialect = ansi::dialect();
    let parsed = parse("CREATE TABLE t (b BLOB(10K))", &dialect);
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    let source = "SELECT 10K";
    let errors = parse(source, &dialect).into_result().unwrap_err();
    assert_eq!(errors.iter().count(), 1, "{errors:?}");
    assert!(matches!(
        errors.first().kind(),
        ParseErrorKind::UnexpectedToken { .. }
    ));
    assert_eq!(&source[errors.first().span()], "10K");
    // The message says what was found: a length, not a number.
    assert_eq!(errors.first().found(), Some(&FoundToken::Length));
    assert!(errors.first().to_string().contains("large-object length"));
    // The plain number and the radix integer are values.
    assert!(parse("SELECT 10, 0x1F", &dialect).errors().is_empty());
}
