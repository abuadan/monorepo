//! The diagnostics a parse produces: all of them in one pass, each with the fix a person would
//! make by hand.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::operator_form::Symbol;
use chronicle_authoring::{
    Applicability, Delimiter, Diagnostic, Dialect, Edit, Expectation, FoundToken, Keyword,
    LexErrorKind, ParseErrorKind, TextRange, parse,
};
use chronicle_dialects::{ansi, postgres, sqlite};

fn diagnose(source: &str) -> Vec<Diagnostic> {
    parse(source, &ansi::dialect())
        .errors()
        .iter()
        .map(|error| error.to_diagnostic(source))
        .collect()
}

/// The text of `source` after applying the first suggestion of the first diagnostic.
fn first_fix(source: &str) -> String {
    let diagnostics = diagnose(source);
    let suggestion = diagnostics[0]
        .suggestions
        .first()
        .unwrap_or_else(|| panic!("no suggestion for {source:?}: {diagnostics:#?}"));
    suggestion.apply(source).expect("the edits apply")
}

#[test]
fn a_misspelt_keyword_is_corrected() {
    assert_eq!(first_fix("SELECT x FORM t"), "SELECT x FROM t");
    assert_eq!(
        first_fix("SELECT x FROM t WHRE x = 1"),
        "SELECT x FROM t WHERE x = 1"
    );
}

#[test]
fn an_unclosed_parenthesis_gets_its_closer() {
    assert_eq!(first_fix("SELECT (1 + 2"), "SELECT (1 + 2)");
    assert_eq!(first_fix("SELECT f(1, 2 FROM t"), "SELECT f(1, 2) FROM t");
}

#[test]
fn a_reserved_word_is_quoted() {
    assert_eq!(first_fix("SELECT 1 AS select"), "SELECT 1 AS \"select\"");
}

#[test]
fn a_trailing_comma_is_removed() {
    assert_eq!(first_fix("SELECT a, b, FROM t"), "SELECT a, b FROM t");
}

#[test]
fn an_unterminated_string_is_closed() {
    assert_eq!(first_fix("SELECT 'abc"), "SELECT 'abc'");
}

#[test]
fn one_pass_reports_every_mistake_in_a_statement() {
    // Misspelt FROM, then an unclosed parenthesis further on.
    let source = "SELECT a, b, FROM t WHERE (x = 1";
    let diagnostics = diagnose(source);
    assert_eq!(diagnostics.len(), 2, "{diagnostics:#?}");
    assert!(diagnostics.iter().all(|d| d.primary_span().is_some()));
}

#[test]
fn separate_statements_each_report() {
    let diagnostics = diagnose("SELECT 1 +; SELECT (2; SELECT 3 FORM t");
    assert_eq!(diagnostics.len(), 3, "{diagnostics:#?}");
}

/// The kind and span of every error in `source`.
fn errors(source: &str, dialect: &Dialect) -> Vec<(ParseErrorKind, TextRange)> {
    parse(source, dialect)
        .errors()
        .iter()
        .map(|error| (error.kind().clone(), error.span()))
        .collect()
}

/// Every fix the diagnostics of `source` offer: its edits and how sure it is.
fn fixes(source: &str, dialect: &Dialect) -> Vec<(Vec<Edit>, Applicability)> {
    parse(source, dialect)
        .errors()
        .iter()
        .flat_map(|error| error.to_diagnostic(source).suggestions)
        .map(|fix| (fix.edits, fix.applicability))
        .collect()
}

fn range(start: usize, end: usize) -> TextRange {
    let size = |offset| u32::try_from(offset).unwrap().into();
    TextRange::new(size(start), size(end))
}

/// `source` ends in a quoted token, opened at `open`, with one error of `kind` over the token, one
/// fix that inserts `closer` at the end, and no note.
#[track_caller]
fn assert_closed_with(
    source: &str,
    dialect: &Dialect,
    open: &str,
    kind: LexErrorKind,
    closer: &str,
) {
    let start = source.find(open).unwrap();
    let end = source.len();
    assert_eq!(
        errors(source, dialect),
        [(ParseErrorKind::Lexical(kind), range(start, end))],
        "{source}"
    );
    assert_eq!(
        fixes(source, dialect),
        [(
            vec![Edit::insert(range(end, end).start(), closer)],
            Applicability::MaybeIncorrect
        )],
        "{source}"
    );
    let notes = parse(source, dialect).errors()[0]
        .to_diagnostic(source)
        .notes;
    assert!(notes.is_empty(), "{source}: {notes:?}");
    let fixed = format!("{source}{closer}");
    assert_eq!(errors(&fixed, dialect), [], "{fixed}");
}

#[test]
fn an_unterminated_string_is_closed_with_its_quote_and_not_its_prefix() {
    let string = LexErrorKind::UnterminatedString;
    for (source, open) in [
        ("SELECT E'abc", "E'"),
        ("SELECT U&'abc", "U&'"),
        ("SELECT 'abc", "'"),
        // A doubled quote is an escaped one, so one more closes the string.
        ("SELECT 'abc''", "'"),
        // Under `E`, a backslash escapes the quote after it.
        (r"SELECT E'abc\'", "E'"),
    ] {
        assert_closed_with(source, &postgres::dialect(), open, string, "'");
    }
}

#[test]
fn a_string_no_quote_alone_would_close_gets_no_fix() {
    // The backslash would escape the quote.
    let source = r"SELECT E'abc\";
    assert_eq!(
        errors(source, &postgres::dialect()),
        [(
            ParseErrorKind::Lexical(LexErrorKind::UnterminatedString),
            range(7, source.len())
        )]
    );
    assert_eq!(fixes(source, &postgres::dialect()), []);
}

#[test]
fn an_unterminated_quoted_identifier_is_closed_with_its_own_quote() {
    let identifier = LexErrorKind::UnterminatedQuotedIdentifier;
    for (source, open, closer) in [
        ("SELECT \"abc", "\"", "\""),
        ("SELECT `abc", "`", "`"),
        ("SELECT [abc", "[", "]"),
    ] {
        assert_closed_with(source, &sqlite::dialect(), open, identifier, closer);
    }
    let prefixed = "SELECT U&\"abc";
    assert_closed_with(prefixed, &postgres::dialect(), "U&", identifier, "\"");
}

#[test]
fn an_unterminated_dollar_string_is_closed_with_its_delimiter() {
    let dollar = LexErrorKind::UnterminatedDollarString;
    for (source, open, closer) in [
        ("SELECT $$abc", "$$", "$$"),
        ("SELECT $tag$abc", "$tag$", "$tag$"),
        // What is already written of the closer is not written again.
        ("SELECT $$abc$", "$$", "$"),
        ("SELECT $tag$abc$ta", "$tag$", "g$"),
    ] {
        assert_closed_with(source, &postgres::dialect(), open, dollar, closer);
    }
}

#[test]
fn a_lexical_error_gets_no_note_about_the_construct_it_is_in() {
    for source in ["SELECT 'abc", "SELECT a, 1abc FROM t", "SELECT /* open"] {
        let diagnostics = diagnose(source);
        assert_eq!(diagnostics.len(), 1, "{source}: {diagnostics:#?}");
        assert_eq!(diagnostics[0].notes, [""; 0], "{source}");
    }
    // An ordinary error there keeps it.
    assert_eq!(diagnose("SELECT FROM t")[0].notes.len(), 1);
}

#[test]
fn a_missing_closer_is_a_guess() {
    // The opener was never closed, but where the closer goes is not known.
    let source = "SELECT f(1, 2 FROM t";
    assert_eq!(
        fixes(source, &ansi::dialect()),
        [(
            vec![Edit::insert(13.into(), ")")],
            Applicability::MaybeIncorrect
        )]
    );
    // The closer is there; what stands before it is wrong.
    let source = "SELECT f(*, 1) FROM t";
    assert_eq!(
        errors(source, &ansi::dialect()),
        [(
            ParseErrorKind::UnexpectedToken {
                found: FoundToken::Symbol(Symbol::Comma),
                expected: Expectation::Symbol(Symbol::RParen),
            },
            range(10, 11)
        )]
    );
    assert_eq!(
        fixes(source, &ansi::dialect()),
        [(
            vec![Edit::insert(10.into(), ")")],
            Applicability::MaybeIncorrect
        )]
    );
}

#[test]
fn a_mistake_in_closed_brackets_is_one_error() {
    let source = "CREATE TABLE t (a VARCHAR(TRUE))";
    assert_eq!(
        errors(source, &ansi::dialect()),
        [(
            ParseErrorKind::UnexpectedToken {
                found: FoundToken::Keyword(Keyword::True.into()),
                expected: Expectation::TypeSize,
            },
            range(26, 30)
        )]
    );
    assert_eq!(fixes(source, &ansi::dialect()), []);
    // One lexical error, however many brackets are around it.
    let source = "SELECT ((1 + 1abc)) FROM t";
    assert_eq!(
        errors(source, &ansi::dialect()),
        [(
            ParseErrorKind::Lexical(LexErrorKind::MalformedNumber),
            range(13, 17)
        )]
    );
    // An unterminated string takes in the rest of the text, so whether the bracket is closed is
    // not known.
    let source = "SELECT (1 + 'abc) FROM t";
    let parsed = parse(source, &ansi::dialect());
    assert_eq!(parsed.errors().len(), 1, "{:?}", parsed.errors());
    assert_eq!(parsed.errors()[0].related_spans().count(), 0);
}

/// The other half of [`a_mistake_in_closed_brackets_is_one_error`]: a bracket nothing closes is a
/// mistake of its own, even at the token where its contents went wrong.
#[test]
fn a_bracket_never_closed_is_reported_beside_the_mistake_in_it() {
    let missing = |found| ParseErrorKind::UnexpectedToken {
        found,
        expected: Expectation::Symbol(Symbol::RParen),
    };
    let from = || FoundToken::Keyword(Keyword::From.into());
    let bad = |found| ParseErrorKind::UnexpectedToken {
        found,
        expected: Expectation::Expression,
    };
    for (source, expected) in [
        (
            "SELECT (1 + FROM t WHERE a IN (2)",
            vec![
                (bad(from()), range(12, 16)),
                (missing(from()), range(12, 16)),
            ],
        ),
        // The one `)` closes the inner bracket.
        (
            "SELECT f(g(1 + FROM t)",
            vec![
                (bad(from()), range(15, 19)),
                (missing(from()), range(15, 19)),
            ],
        ),
        // A `)` of the next statement closes nothing in this one.
        (
            "SELECT (1 + FROM t; SELECT 1 )",
            vec![
                (bad(from()), range(12, 16)),
                (missing(from()), range(12, 16)),
            ],
        ),
        (
            "SELECT (1 + 1abc FROM t",
            vec![
                (
                    ParseErrorKind::Lexical(LexErrorKind::MalformedNumber),
                    range(12, 16),
                ),
                (missing(FoundToken::Unrecognized), range(12, 16)),
            ],
        ),
        (
            "SELECT (1 +",
            vec![
                (
                    ParseErrorKind::UnexpectedEof {
                        expected: Expectation::Expression,
                    },
                    range(11, 11),
                ),
                (
                    ParseErrorKind::UnclosedDelimiter {
                        delimiter: Delimiter::Parenthesis,
                    },
                    range(11, 11),
                ),
            ],
        ),
    ] {
        let found = errors(source, &ansi::dialect());
        assert_eq!(found[..expected.len()], expected, "{source}");
    }
}

/// What a catalogued type takes in its brackets, whichever type it is: one or two numbers. What a
/// type the dialect does not know takes is the dialect's to say: in SQLite the same, in Postgres
/// anything (`geometry('POINT', 4326)`).
#[test]
fn a_known_type_takes_one_or_two_numbers() {
    let no_size = |sql: &str, found: FoundToken, start: usize, end: usize| {
        assert_eq!(
            errors(sql, &sqlite::dialect()),
            [(
                ParseErrorKind::UnexpectedToken {
                    found,
                    expected: Expectation::TypeSize,
                },
                range(start, end)
            )],
            "{sql}"
        );
    };
    no_size("SELECT CAST(a AS VARCHAR('q'))", FoundToken::String, 25, 28);
    no_size(
        "SELECT CAST(a AS VARCHAR(?))",
        FoundToken::Parameter,
        25,
        26,
    );
    no_size(
        "SELECT CAST(a AS DECIMAL(1, 'q'))",
        FoundToken::String,
        28,
        31,
    );
    no_size("SELECT CAST(a AS INTEGER('q'))", FoundToken::String, 25, 28);
    no_size(
        "SELECT CAST(a AS geometry('POINT', 4326, 1))",
        FoundToken::String,
        26,
        33,
    );

    let source = "SELECT CAST(a AS DECIMAL(1,2,3,4))";
    assert_eq!(
        errors(source, &ansi::dialect()),
        [(
            ParseErrorKind::UnexpectedToken {
                found: FoundToken::Symbol(Symbol::Comma),
                expected: Expectation::Symbol(Symbol::RParen),
            },
            range(28, 29)
        )]
    );
    let source = "SELECT CAST(a AS DECIMAL(1, 2,))";
    assert_eq!(errors(source, &ansi::dialect())[0].1, range(29, 30));

    for valid in [
        "SELECT CAST(a AS DECIMAL(10))",
        "SELECT CAST(a AS DECIMAL(10, 2))",
        // SQLite takes two sizes for any type.
        "SELECT CAST(a AS VARCHAR(10, 2))",
        "SELECT CAST(a AS TIMESTAMP(3))",
        "SELECT CAST(a AS geometry(4326, 1))",
    ] {
        assert_eq!(errors(valid, &sqlite::dialect()), [], "{valid}");
    }
    let valid = "SELECT CAST(a AS geometry('POINT', 4326, 1))";
    assert_eq!(errors(valid, &postgres::dialect()), [], "{valid}");
}
