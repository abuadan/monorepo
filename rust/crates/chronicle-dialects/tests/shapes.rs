//! Token shapes in every built-in dialect (M20-24): each declared number form, string prefix,
//! quoting and parameter style lexes with its expected `Shape`, and the grammar accepts or refuses
//! each shape as a value for a stated reason. One table per dialect.
//!
//! A shape is described as text so the table reads at a glance and no expectation is built from
//! the lexer's private parts: it is read only through the shape's own accessors.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::lexical::{Escapes, IdentifierContent, StringContent, SurrogatePairs};
use chronicle_authoring::{
    CheckedContent, Dialect, Lexer, NumberShape, ParseErrorKind, Shape, SourceText, StringQuoting,
    TokenKind, parse,
};
use chronicle_dialects::{ansi, postgres, snowflake, sqlite};

/// The shape of a token, as one line.
fn describe(shape: Shape, text: &str) -> String {
    match shape {
        Shape::Plain => "plain".to_owned(),
        Shape::Number(NumberShape::Decimal) => "number decimal".to_owned(),
        Shape::Number(NumberShape::Radix(radix)) => format!("number radix {radix:?}"),
        Shape::Number(NumberShape::Length(multiplier)) => {
            format!("number length {multiplier:?}")
        }
        Shape::String(string) => {
            let quoting = match string.quoting() {
                StringQuoting::Quoted { escapes, parts } => format!("quoted {escapes:?} {parts:?}"),
                StringQuoting::Dollar { tag_len } => format!("dollar {tag_len}"),
            };
            format!(
                "string prefix={} content={:?} {quoting}",
                string.prefix(text).unwrap_or("-"),
                string.content()
            )
        }
        Shape::QuotedIdentifier(name) => format!(
            "identifier prefix={} content={:?} {:?}",
            name.prefix(text).unwrap_or("-"),
            name.content(),
            name.quote()
        ),
        Shape::Parameter(style) => format!("parameter {style:?}"),
        Shape::PrefixedWord(word) => format!("prefixed {}", word.prefix(text).unwrap_or("?")),
        Shape::Unterminated(missing) => {
            format!("unterminated, needs {}", missing.text(text).unwrap_or("?"))
        }
    }
}

/// Whether `SELECT <sample>` is a value the grammar takes.
#[derive(Clone, Copy)]
enum Value {
    Accepted,
    /// Refused with the first error's code, for the stated reason.
    Refused {
        code: &'static str,
        why: &'static str,
    },
}

struct Row {
    sample: &'static str,
    shape: &'static str,
    value: Value,
}

const fn row(sample: &'static str, shape: &'static str) -> Row {
    Row {
        sample,
        shape,
        value: Value::Accepted,
    }
}

const UNEXPECTED: &str = "chronicle::parse::unexpected_token";
const MALFORMED_NUMBER: &str = "chronicle::lex::malformed_number";
const UNTERMINATED: &str = "chronicle::lex::unterminated_string";
const INVALID_NAME: &str = "chronicle::lex::invalid_name";

const fn refused(
    sample: &'static str,
    shape: &'static str,
    code: &'static str,
    why: &'static str,
) -> Row {
    Row {
        sample,
        shape,
        value: Value::Refused { code, why },
    }
}

/// The one significant token of `source`, lexed under `dialect`.
fn only_token(source: &str, dialect: &Dialect) -> (Shape, TokenKind) {
    let tokens: Vec<_> = Lexer::new(
        SourceText::try_from(source).unwrap(),
        dialect.checked_lexical(),
    )
    .collect();
    assert_eq!(tokens.len(), 1, "{source:?} is one token: {tokens:?}");
    (tokens[0].shape(), tokens[0].kind())
}

fn check_dialect(name: &str, dialect: &Dialect, rows: &[Row]) {
    let mut failures = Vec::new();
    for row in rows {
        let (shape, _) = only_token(row.sample, dialect);
        let described = describe(shape, row.sample);
        if described != row.shape {
            failures.push(format!(
                "{name} {:?}: expected `{}`, got `{described}`",
                row.sample, row.shape
            ));
        }
        let source = format!("SELECT {}", row.sample);
        let parsed = parse(&source, dialect);
        match row.value {
            Value::Accepted if !parsed.errors().is_empty() => failures.push(format!(
                "{name} {source:?}: expected to be accepted, got {:?}",
                parsed.errors()
            )),
            Value::Refused { why, .. } if parsed.errors().is_empty() => {
                failures.push(format!("{name} {source:?}: expected refusal ({why})"));
            }
            Value::Refused { code, why } => {
                let actual = parsed.errors()[0].code().to_string();
                if actual != code {
                    failures.push(format!(
                        "{name} {source:?}: refused for `{actual}`, expected `{code}` ({why})"
                    ));
                }
            }
            Value::Accepted => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn ansi_lexes_every_declared_form_with_its_shape() {
    let continued = "'a'\n'b'";
    check_dialect(
        "ansi",
        &ansi::dialect(),
        &[
            row("1", "number decimal"),
            row("1.5", "number decimal"),
            row(".5", "number decimal"),
            row("5.", "number decimal"),
            row("1.5E3", "number decimal"),
            row("1_000", "number decimal"),
            row("0x1F", "number radix Hex"),
            row("0o17", "number radix Octal"),
            row("0b101", "number radix Binary"),
            refused(
                "10K",
                "number length Kilo",
                UNEXPECTED,
                "a length is no value",
            ),
            refused(
                "3m",
                "number length Mega",
                UNEXPECTED,
                "a length is no value",
            ),
            refused(
                "2G",
                "number length Giga",
                UNEXPECTED,
                "a length is no value",
            ),
            refused(
                "4T",
                "number length Tera",
                UNEXPECTED,
                "a length is no value",
            ),
            refused(
                "5p",
                "number length Peta",
                UNEXPECTED,
                "a length is no value",
            ),
            row("'a'", "string prefix=- content=Text quoted Doubled One"),
            row(
                continued,
                "string prefix=- content=Text quoted Doubled Continued",
            ),
            row("N'a'", "string prefix=N content=Text quoted Doubled One"),
            row("X'0F'", "string prefix=X content=Hex quoted Doubled One"),
            row(
                "U&'a'",
                "string prefix=U& content=UnicodeEscapes(Rejected) quoted Doubled One",
            ),
            row(
                "_utf8'a'",
                "string prefix=_utf8 content=Text quoted Doubled One",
            ),
            row("\"a\"", "identifier prefix=- content=Text DoubleQuote"),
            row(
                "U&\"a\"",
                "identifier prefix=U& content=UnicodeEscapes(Rejected) DoubleQuote",
            ),
            row("t", "plain"),
            refused("1abc", "plain", MALFORMED_NUMBER, "a malformed number"),
            refused(
                "'open",
                "unterminated, needs '",
                UNTERMINATED,
                "an unterminated string",
            ),
            refused("?", "plain", UNEXPECTED, "a symbol, not a value"),
        ],
    );
}

#[test]
fn postgres_lexes_every_declared_form_with_its_shape() {
    check_dialect(
        "postgres",
        &postgres::dialect(),
        &[
            row("1", "number decimal"),
            row(".5", "number decimal"),
            row("0x1F", "number radix Hex"),
            row("0o17", "number radix Octal"),
            row("0b101", "number radix Binary"),
            row("5.", "number decimal"),
            row("1.5E3", "number decimal"),
            row("1_000", "number decimal"),
            refused(
                "10K",
                "plain",
                MALFORMED_NUMBER,
                "trailing junk after a number",
            ),
            row("'a'", "string prefix=- content=Text quoted Doubled One"),
            row(
                "'a'\n'b'",
                "string prefix=- content=Text quoted Doubled Continued",
            ),
            row("N'a'", "string prefix=N content=Text quoted Doubled One"),
            row("X'0F'", "string prefix=X content=Hex quoted Doubled One"),
            row(
                "U&'a'",
                "string prefix=U& content=UnicodeEscapes(OneCharacter) quoted Doubled One",
            ),
            row(
                "E'it\\'s'",
                "string prefix=E content=Text quoted DoubledOrBackslash One",
            ),
            row(
                "e'a'",
                "string prefix=e content=Text quoted DoubledOrBackslash One",
            ),
            row("$$a$$", "string prefix=- content=Text dollar 0"),
            row("$tag$a$tag$", "string prefix=- content=Text dollar 3"),
            row("\"a\"", "identifier prefix=- content=Text DoubleQuote"),
            row(
                "U&\"a\"",
                "identifier prefix=U& content=UnicodeEscapes(OneCharacter) DoubleQuote",
            ),
            row("$1", "parameter DollarNumber"),
        ],
    );
}

#[test]
fn snowflake_lexes_every_declared_form_with_its_shape() {
    check_dialect(
        "snowflake",
        &snowflake::dialect(),
        &[
            row("1", "number decimal"),
            row(".5", "number decimal"),
            row(
                "'a'",
                "string prefix=- content=Text quoted DoubledOrBackslash One",
            ),
            row(
                "'it\\'s'",
                "string prefix=- content=Text quoted DoubledOrBackslash One",
            ),
            row("X'0F'", "string prefix=X content=Hex quoted Doubled One"),
            row("$$a$$", "string prefix=- content=Text dollar 0"),
            row("\"a\"", "identifier prefix=- content=Text DoubleQuote"),
            refused(
                "@stage",
                "prefixed @",
                UNEXPECTED,
                "a stage name is a table source, not a value",
            ),
            // An errored prefixed word keeps its prefix beside the `InvalidName` error.
            refused(
                "@é",
                "prefixed @",
                INVALID_NAME,
                "`é` is no name under Snowflake's ASCII repertoire",
            ),
        ],
    );
}

#[test]
fn sqlite_lexes_every_declared_form_with_its_shape() {
    check_dialect(
        "sqlite",
        &sqlite::dialect(),
        &[
            row("1", "number decimal"),
            row(".5", "number decimal"),
            row("5.", "number decimal"),
            row("1.5E3", "number decimal"),
            row("0x1F", "number radix Hex"),
            row("1_000", "number decimal"),
            row("'a'", "string prefix=- content=Text quoted Doubled One"),
            row("X'0F'", "string prefix=X content=Hex quoted Doubled One"),
            row("\"a\"", "identifier prefix=- content=Text DoubleQuote"),
            row("`a`", "identifier prefix=- content=Text Backtick"),
            row("[a]", "identifier prefix=- content=Text Bracket"),
            row("?", "parameter Question"),
            row("?2", "parameter QuestionNumber"),
            row(":name", "parameter ColonName"),
        ],
    );
}

/// Each declared string prefix states its content kind and its escape rule, in every dialect.
#[test]
fn every_declared_string_prefix_states_its_content_and_escapes() {
    use Escapes::{Doubled, DoubledOrBackslash};
    use StringContent::{Hex, Text, UnicodeEscapes};
    use SurrogatePairs::{OneCharacter, Rejected};
    let declared = |dialect: &Dialect| -> Vec<(String, StringContent, Escapes)> {
        dialect
            .lexical()
            .string_prefixes
            .iter()
            .map(|prefix| {
                (
                    prefix.spelling().to_owned(),
                    prefix.content(),
                    prefix.escapes(),
                )
            })
            .collect()
    };
    let spelled =
        |prefixes: &[(&str, StringContent, Escapes)]| -> Vec<(String, StringContent, Escapes)> {
            prefixes
                .iter()
                .map(|&(spelling, content, escapes)| (spelling.to_owned(), content, escapes))
                .collect()
        };
    assert_eq!(
        declared(&ansi::dialect()),
        spelled(&[
            ("N", Text, Doubled),
            ("X", Hex, Doubled),
            ("U&", UnicodeEscapes(Rejected), Doubled)
        ])
    );
    assert_eq!(
        declared(&postgres::dialect()),
        spelled(&[
            ("N", Text, Doubled),
            ("X", Hex, Doubled),
            ("U&", UnicodeEscapes(OneCharacter), Doubled),
            ("E", Text, DoubledOrBackslash),
        ])
    );
    assert_eq!(
        declared(&snowflake::dialect()),
        spelled(&[("X", Hex, Doubled)])
    );
    assert_eq!(
        declared(&sqlite::dialect()),
        spelled(&[("X", Hex, Doubled)])
    );
}

/// Each declared identifier prefix states its content kind, in every dialect.
#[test]
fn every_declared_identifier_prefix_states_its_content() {
    let declared = |dialect: &Dialect| -> Vec<(String, IdentifierContent)> {
        dialect
            .lexical()
            .identifier_prefixes
            .iter()
            .map(|prefix| (prefix.spelling().to_owned(), prefix.content()))
            .collect()
    };
    let unicode = |pairs| vec![("U&".to_owned(), IdentifierContent::UnicodeEscapes(pairs))];
    assert_eq!(
        declared(&ansi::dialect()),
        unicode(SurrogatePairs::Rejected)
    );
    assert_eq!(
        declared(&postgres::dialect()),
        unicode(SurrogatePairs::OneCharacter)
    );
    assert_eq!(declared(&snowflake::dialect()), vec![]);
    assert_eq!(declared(&sqlite::dialect()), vec![]);
}

#[test]
fn postgres_backslash_escapes_belong_to_the_e_prefix_alone() {
    let postgres = postgres::dialect();
    // `E'it\'s'` is one closed string; the escaped quote does not end it.
    let source = "SELECT E'it\\'s'";
    let tokens: Vec<_> = Lexer::new(
        SourceText::try_from(source).unwrap(),
        postgres.checked_lexical(),
    )
    .filter(|token| token.kind() == TokenKind::String)
    .collect();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].text(), "E'it\\'s'");
    assert_eq!(tokens[0].error(), None);
    // One part: the shape says the quoted string is not continued.
    let Shape::String(shape) = tokens[0].shape() else {
        panic!("a string shape");
    };
    assert_eq!(
        shape.quoting(),
        StringQuoting::Quoted {
            escapes: Escapes::DoubledOrBackslash,
            parts: chronicle_authoring::StringParts::One
        }
    );
    assert!(parse(source, &postgres).errors().is_empty());

    // An unprefixed string has no backslash escape: `'a\'` is one string ending in a backslash.
    let source = "SELECT 'a\\'";
    let tokens: Vec<_> = Lexer::new(
        SourceText::try_from(source).unwrap(),
        postgres.checked_lexical(),
    )
    .filter(|token| token.kind() == TokenKind::String)
    .collect();
    assert_eq!(tokens.len(), 1);
    assert_eq!(tokens[0].text(), "'a\\'");
    assert_eq!(tokens[0].error(), None);
}

#[test]
fn a_hex_string_is_checked_by_its_content_kind_in_ansi() {
    assert!(parse("SELECT X'0F'", &ansi::dialect()).errors().is_empty());
    assert!(parse("SELECT X''", &ansi::dialect()).errors().is_empty());
    let source = "SELECT X'zz'";
    let errors = parse(source, &ansi::dialect()).into_result().unwrap_err();
    assert_eq!(errors.iter().count(), 1, "{errors:?}");
    let error = errors.first();
    assert_eq!(
        error.kind(),
        &ParseErrorKind::InvalidStringContent {
            content: CheckedContent::Hex
        }
    );
    assert_eq!(&source[error.span()], "X'zz'");
}

/// A shape recomputed from a syntax token, with the dialect it was parsed with, equals the shape
/// the lexer stored (M20-24, "Drawbacks addressed" 2). Run over every token of each dialect's
/// conformance fixture and of every sample above.
#[test]
fn parse_shape_equals_the_shape_stored_at_lex_time() {
    let fixtures: [(&str, Dialect, &str); 4] = [
        ("ansi", ansi::dialect(), include_str!("ansi.sql")),
        (
            "postgres",
            postgres::dialect(),
            include_str!("postgres.sql"),
        ),
        (
            "snowflake",
            snowflake::dialect(),
            include_str!("snowflake.sql"),
        ),
        ("sqlite", sqlite::dialect(), include_str!("sqlite.sql")),
    ];
    let extra =
        "SELECT 10K, X'0F', U&'a', 'a'\n'b', \"a\", 0x1F, 1.5E3, $$a$$, @stage, ?2, :n, [a], E'a'";
    for (name, dialect, fixture) in &fixtures {
        for source in [*fixture, extra] {
            let parsed = parse(source, dialect);
            let syntax = parsed.syntax();
            let stored: Vec<_> = Lexer::new(
                SourceText::try_from(source).unwrap(),
                dialect.checked_lexical(),
            )
            .collect();
            let mut checked = 0;
            for token in stored {
                let Some(found) = syntax
                    .descendants_with_tokens()
                    .filter_map(|element| element.into_token())
                    .find(|candidate| candidate.text_range() == token.span())
                else {
                    panic!("{name}: no syntax token at {:?}", token.span());
                };
                assert_eq!(
                    parsed.shape(&found),
                    Some(token.shape()),
                    "{name}: {:?}",
                    token.text()
                );
                checked += 1;
            }
            assert!(checked > 0);
        }
    }
}

/// `BLOB` is a type of `ansi` and SQLite. In Postgres it is a name like any other: a type somebody may
/// have created, whose meaning is not known. Snowflake says it does not have it
/// (`tests/snowflake_rules.rs`).
#[test]
fn blob_is_accepted_in_every_dialect_but_snowflake() {
    for (name, dialect) in [
        ("ansi", ansi::dialect()),
        ("postgres", postgres::dialect()),
        ("sqlite", sqlite::dialect()),
    ] {
        let parsed = parse("CREATE TABLE t (b BLOB)", &dialect);
        assert!(parsed.errors().is_empty(), "{name}: {:?}", parsed.errors());
    }
}
