//! Extensions that rules run.

use super::*;

/// `PRAGMA <name> = <ON | OFF | literal>`: the value is parsed by Rust code.
#[derive(Debug)]
struct PragmaValue;

impl chronicle_authoring::extension::ParserExtension for PragmaValue {
    fn parse(
        &self,
        cx: &mut dyn chronicle_authoring::extension::ExtensionContext,
    ) -> Result<(), chronicle_authoring::extension::ExtensionFailed> {
        if cx.at_word(0, "ON") || cx.at_word(0, "OFF") {
            cx.bump_keyword()
        } else {
            cx.parse(spec::Primitive::Literal)
                .map_err(|_| cx.expected("`ON`, `OFF` or a literal"))
        }
    }
}

fn pragma_dialect() -> Dialect {
    use spec::{extension, name, seq, symbol, word};
    over_ansi("pragma", ansi::dialect().lexical().clone())
        .reserve([Word::other("PRAGMA")])
        .extension(name!("pragma_value"), PragmaValue)
        .statement_form(FormSpec::new(
            name!("pragma"),
            NodeRef::Private(node_name!("Pragma")),
            seq([
                word(Word::other("PRAGMA")),
                name(),
                symbol(Symbol::Eq),
                extension(name!("pragma_value")),
            ]),
        ))
        .build()
        .unwrap()
}

#[test]
fn a_registered_extension_parses_part_of_a_rule() {
    let dialect = pragma_dialect();
    for source in [
        "PRAGMA foreign_keys = ON",
        "PRAGMA cache_size = 2000",
        "PRAGMA x = 'a'",
    ] {
        let output = parse(source, &dialect);
        assert!(
            output.errors().is_empty(),
            "{source}: {:?}",
            output.errors()
        );
        assert_eq!(output.syntax().to_string(), source);
    }
}

#[test]
fn an_extension_failure_is_reported_where_it_happened() {
    let source = "PRAGMA x = FROM";
    let error = parse(source, &pragma_dialect()).into_result().unwrap_err();
    assert_eq!(
        error.first().expected(),
        Some(&Expectation::Named("`ON`, `OFF` or a literal".into()))
    );
    assert_eq!(error.first().span(), text_range(11, 15));
}

#[test]
fn a_rule_naming_an_unregistered_extension_is_rejected_at_build() {
    use spec::{extension, seq, word};
    let result = over_ansi("bad", ansi::dialect().lexical().clone())
        .reserve([Word::other("PRAGMA")])
        .statement_form(FormSpec::new(
            name!("pragma"),
            NodeRef::Private(node_name!("Pragma")),
            seq([word(Word::other("PRAGMA")), extension(name!("missing"))]),
        ))
        .build();
    assert!(matches!(result, Err(DialectError::UnknownExtension { .. })));
}

#[test]
fn the_ansi_dialect_adds_no_constructs() {
    assert!(chronicle_authoring::added_constructs(ansi::dialect().syntax()).is_empty());
}

#[test]
fn added_constructs_list_what_a_dialect_adds_with_the_kinds_parse_produces() {
    use chronicle_authoring::{DialectForm, added_constructs};
    let dialect = qualify_and_stage();
    let added = added_constructs(dialect.syntax());

    let summary: Vec<(&str, DialectForm)> = added
        .iter()
        .map(|construct| (construct.name.as_str(), construct.form))
        .collect();
    assert_eq!(
        summary,
        [
            ("qualify", DialectForm::Clause),
            ("stage_reference", DialectForm::TableSource),
        ]
    );

    let root = parse("SELECT a FROM @stage QUALIFY a > 1", &dialect).syntax();
    for construct in &added {
        assert!(
            root.descendants().any(|node| node.kind() == construct.kind),
            "no {} node for `{}`",
            construct.name,
            construct.name
        );
    }
}

// Unicode literals: `U&'..'` and `U&".."` with an optional `UESCAPE` (SQL:2023 5.2, 5.3).

/// `TAKE x`: an extension that consumes the next token with plain `bump`, which does not say
/// whether a word is a keyword or a name.
#[derive(Debug)]
struct TakesAnyToken;

impl chronicle_authoring::extension::ParserExtension for TakesAnyToken {
    fn parse(
        &self,
        cx: &mut dyn chronicle_authoring::extension::ExtensionContext,
    ) -> Result<(), chronicle_authoring::extension::ExtensionFailed> {
        cx.bump()
    }
}

fn take_dialect() -> Dialect {
    use spec::{extension, seq, word};
    over_ansi("take", ansi::dialect().lexical().clone())
        .reserve([Word::other("TAKE")])
        .extension(name!("take_any"), TakesAnyToken)
        .statement_form(FormSpec::new(
            name!("take"),
            NodeRef::Private(node_name!("Take")),
            seq([word(Word::other("TAKE")), extension(name!("take_any"))]),
        ))
        .build()
        .unwrap()
}

#[test]
fn an_extension_that_bumps_a_word_fails_and_names_itself() {
    let parsed = parse("TAKE x", &take_dialect());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    let error = &parsed.errors()[0];
    assert_eq!(
        error.kind(),
        &ParseErrorKind::WordWithoutKind {
            construct: "take_any".into()
        }
    );
    assert_eq!(error.span(), text_range(5, 6));
    assert!(parse("TAKE 1", &take_dialect()).errors().is_empty());
}

#[test]
fn an_extension_that_bumps_at_the_end_of_input_fails() {
    let error = first_error("TAKE ", &take_dialect());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedEof {
            expected: Expectation::AnyToken
        }
    );
    assert_eq!(error.span(), text_range(4, 4));
}

/// `KEY x`: an extension that consumes the next token as a keyword, whatever it is.
#[derive(Debug)]
struct TakesAKeyword;

impl chronicle_authoring::extension::ParserExtension for TakesAKeyword {
    fn parse(
        &self,
        cx: &mut dyn chronicle_authoring::extension::ExtensionContext,
    ) -> Result<(), chronicle_authoring::extension::ExtensionFailed> {
        cx.bump_keyword()
    }
}

fn key_dialect() -> Dialect {
    use spec::{extension, seq, word};
    over_ansi("key", ansi::dialect().lexical().clone())
        .reserve([Word::other("KEY")])
        .extension(name!("key_word"), TakesAKeyword)
        .statement_form(FormSpec::new(
            name!("key"),
            NodeRef::Private(node_name!("Key")),
            seq([word(Word::other("KEY")), extension(name!("key_word"))]),
        ))
        .build()
        .unwrap()
}

#[test]
fn an_extension_that_bumps_a_keyword_at_a_non_word_fails() {
    let error = first_error("KEY (", &key_dialect());
    assert!(
        matches!(
            error.kind(),
            ParseErrorKind::UnexpectedToken {
                expected: Expectation::AnyWord,
                ..
            }
        ),
        "{error:?}"
    );
    assert_eq!(error.span(), text_range(4, 5));
    assert!(parse("KEY x", &key_dialect()).errors().is_empty());
}

#[test]
fn an_extension_that_bumps_a_keyword_at_the_end_of_input_fails() {
    let error = first_error("KEY ", &key_dialect());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::UnexpectedEof {
            expected: Expectation::AnyWord
        }
    );
    assert_eq!(error.span(), text_range(3, 3));
}

// M20-15: a chain of same-level, left-associative operators is one flat node, so a tree's depth
// does not grow with a chain's length; real nesting is bounded by `MAX_DEPTH`.
