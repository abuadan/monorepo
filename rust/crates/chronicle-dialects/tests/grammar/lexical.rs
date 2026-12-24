//! What a dialect's lexing changes in the grammar.

use super::*;

#[test]
fn brackets_are_subscripts_unless_the_dialect_quotes_with_them() {
    let pg = over_ansi("pg", ansi::dialect().lexical().clone())
        .build()
        .unwrap();
    let parsed = parse(
        "SELECT x::int[], y::text[][], z::numeric(10, 2)[3] FROM t",
        &pg,
    );
    assert!(parsed.errors().is_empty(), "{:?}", parsed.errors());
    assert_eq!(
        parsed.syntax().text().to_string(),
        "SELECT x::int[], y::text[][], z::numeric(10, 2)[3] FROM t"
    );
    let types: Vec<String> = parsed
        .syntax()
        .descendants()
        .filter(|n| n.kind() == SyntaxKind::DataType)
        .map(|n| n.text().to_string())
        .collect();
    assert!(
        types.contains(&"int[]".to_owned()) && types.contains(&"text[][]".to_owned()),
        "{types:?}"
    );
    // An unclosed bracket names what is missing.
    let broken = parse("SELECT x::int[ FROM t", &pg);
    assert!(
        broken
            .errors()
            .iter()
            .any(|e| e.expected() == Some(&Expectation::Symbol(Symbol::RBracket)))
    );
    // ANSI SQL has no bracket quoting, so `[a]` is not an identifier there.
    assert!(
        !parse("SELECT [a] FROM t", &ansi::dialect())
            .errors()
            .is_empty()
    );
    // T-SQL quotes with brackets and has no subscripts.
    let tsql = over_ansi(
        "tsql",
        chronicle_authoring::lexical::LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::DoubleQuote, IdentifierQuote::Bracket],
            symbols: Vec::new(),
            ..ansi::dialect().lexical().clone()
        },
    )
    .build()
    .unwrap();
    assert!(parse("SELECT [a] FROM [t]", &tsql).errors().is_empty());
    assert!(!parse("SELECT x ] FROM t", &tsql).errors().is_empty());
    // A dialect that declares both is refused: `[` would have two readings.
    let both = over_ansi(
        "both",
        chronicle_authoring::lexical::LexicalConfig {
            identifier_quotes: vec![IdentifierQuote::DoubleQuote, IdentifierQuote::Bracket],
            ..ansi::dialect().lexical().clone()
        },
    )
    .build();
    assert_eq!(
        both.err(),
        Some(DialectError::BracketQuoteAndSymbol {
            symbol: Symbol::LBracket
        })
    );
}

fn lexical_dialect() -> Dialect {
    let ansi = ansi::dialect().lexical().clone();
    let lexical = chronicle_authoring::lexical::LexicalConfig {
        symbols: [ansi.symbols.clone(), vec![Symbol::LongArrow]].concat(),
        string_escapes: chronicle_authoring::lexical::Escapes::DoubledOrBackslash,
        block_comments: chronicle_authoring::lexical::BlockComment::Nested,
        string_prefixes: vec![
            chronicle_authoring::lexical::StringPrefix::new(
                "E",
                chronicle_authoring::lexical::StringContent::Text,
                chronicle_authoring::lexical::Escapes::DoubledOrBackslash,
            )
            .unwrap(),
            chronicle_authoring::lexical::StringPrefix::new(
                "X",
                chronicle_authoring::lexical::StringContent::Hex,
                chronicle_authoring::lexical::Escapes::Doubled,
            )
            .unwrap(),
        ],
        parameters: chronicle_authoring::ParameterStyles::from([
            chronicle_authoring::DeclaredParameter::DollarNumber,
            chronicle_authoring::DeclaredParameter::ColonName,
            chronicle_authoring::DeclaredParameter::QuestionMark,
        ]),
        ..ansi
    };
    over_ansi("lexical", lexical)
        .operator(OperatorLevel::Additive, Operator::infix(Symbol::Arrow))
        .operator(OperatorLevel::Additive, Operator::infix(Symbol::LongArrow))
        .build()
        .unwrap()
}

#[test]
fn dialect_lexical_options_reach_the_parser() {
    let d = lexical_dialect();
    for source in [
        r"SELECT E'it\'s', X'ff', 'plain' FROM t",
        "SELECT /* a /* nested */ b */ 1",
        "SELECT a FROM t WHERE b = $1 AND c = :name AND d = ?",
        "SELECT j -> 'k' ->> 'v' FROM t",
    ] {
        let parsed = parse(source, &d);
        assert!(
            parsed.errors().is_empty(),
            "{source}: {:?}",
            parsed.errors()
        );
        assert_eq!(parsed.syntax().text().to_string(), source);
    }
    // The same text under ANSI is not accepted: the options belong to the dialect.
    assert!(
        !parse(
            "SELECT a FROM t WHERE b = $1 AND c = :name",
            &ansi::dialect()
        )
        .errors()
        .is_empty()
    );
    assert!(
        !parse("SELECT j -> 'k'", &ansi::dialect())
            .errors()
            .is_empty()
    );
}

#[test]
fn bad_lexical_declarations_are_rejected_when_the_dialect_is_built() {
    use chronicle_authoring::lexical::{Escapes, StringContent};
    assert!(
        chronicle_authoring::lexical::StringPrefix::new(
            "U&&",
            StringContent::Text,
            Escapes::Doubled
        )
        .is_err()
    );
    assert!(
        chronicle_authoring::lexical::StringPrefix::new(
            "U&",
            StringContent::Text,
            Escapes::Doubled
        )
        .is_ok()
    );
    assert!(chronicle_authoring::operator_form::Symbol::custom("a>").is_err());
    // An operator may use only a symbol the lexer reads: the common set or a declared one.
    let undeclared = over_ansi("undeclared", ansi::dialect().lexical().clone())
        .operator(OperatorLevel::Additive, Operator::infix(Symbol::LongArrow))
        .build();
    assert_eq!(
        undeclared.err(),
        Some(DialectError::UndeclaredSymbol {
            symbol: Symbol::LongArrow,
            used_by: "the operator `->>`".to_owned(),
        })
    );
}

fn subscript_dialect() -> Dialect {
    ansi::dialect()
}

#[test]
fn arrays_parse_where_brackets_are_punctuation() {
    for source in [
        "SELECT ARRAY[1, 2, 3]",
        "SELECT ARRAY[]",
        "SELECT ARRAY[ARRAY[1], ARRAY[2]]",
    ] {
        let output = parse(source, &subscript_dialect());
        assert!(
            output.errors().is_empty(),
            "{source}: {:?}",
            output.errors()
        );
        assert_eq!(output.syntax().to_string(), source);
    }
}

#[test]
fn interval_typed_literals_and_structs_parse_as_one_expression_each() {
    let dialect = ansi::dialect();
    for source in [
        "SELECT INTERVAL '1' DAY",
        "SELECT INTERVAL '1-2' YEAR TO MONTH",
        "SELECT INTERVAL 3 HOUR + x FROM t",
        "SELECT INTERVAL '1 day'",
        "SELECT DATE '2024-01-01', TIMESTAMP '2024-01-01 00:00:00' - x FROM t",
        "SELECT STRUCT(1 AS a, 2, 'x' AS c)",
        "SELECT x FROM t WHERE d > DATE '2024-01-01' + INTERVAL '1' DAY",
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
fn a_column_named_like_a_literal_word_is_still_a_column() {
    let dialect = ansi::dialect();
    for source in [
        "SELECT date FROM t",
        "SELECT interval, array, struct, time FROM t",
        "SELECT date + 1 FROM t",
    ] {
        let output = parse(source, &dialect);
        assert!(
            output.errors().is_empty(),
            "{source}: {:?}",
            output.errors()
        );
    }
}

#[test]
fn a_malformed_interval_is_reported() {
    let error = parse("SELECT INTERVAL '1' DAY TO", &ansi::dialect())
        .into_result()
        .unwrap_err();
    assert!(!error.first().to_string().is_empty());
}
