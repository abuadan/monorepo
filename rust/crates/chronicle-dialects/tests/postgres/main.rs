//! The statements and query terms Postgres adds to ANSI (M20-19): their nodes, their spans and
//! their errors.

#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code: a panic is a failed test (R4).

use chronicle_authoring::operator_form::{Symbol, Word};
use chronicle_authoring::spec::{NamePosition, Separator, Terminal};
use chronicle_authoring::{
    Delimiter, Expectation, FoundToken, IdentifierQuote, Parse, ParseErrorKind, SyntaxElement,
    SyntaxKind, SyntaxNode, parse,
};
use chronicle_dialect_testing::check_invariants;
use chronicle_dialects::postgres;
use std::ops::Range;

mod access;
mod dispatch;
mod indexes;
mod objects;
mod queries;
mod recovery;
mod routines;
mod sequences;
mod sessions;
mod triggers;
mod unsupported;
mod wrapped;

fn range(node: &SyntaxNode) -> Range<usize> {
    let range = node.text_range();
    usize::from(range.start())..usize::from(range.end())
}

/// Parse `source`, which has no error, and check what every dialect guarantees.
fn clean(source: &str) -> Parse {
    let postgres = postgres::dialect();
    let parsed = parse(source, &postgres);
    assert!(
        parsed.errors().is_empty(),
        "{source}: {:?}",
        parsed.errors()
    );
    if let Err(problem) = check_invariants(&postgres, source) {
        panic!("{source}: {problem}");
    }
    parsed
}

/// The names of the statements' node kinds, in order.
fn statements(source: &str) -> Vec<String> {
    let parsed = clean(source);
    let kinds = parsed.syntax().children().map(|node| node.kind());
    kinds
        .map(|kind| parsed.kind_name(kind).to_string())
        .collect()
}

/// Every one of `sources` is one statement, a node of `kind` over the whole text.
fn all_are(kind: &str, sources: &[&str]) {
    for source in sources {
        let parsed = clean(source);
        let found: Vec<_> = parsed
            .syntax()
            .children()
            .map(|node| (parsed.kind_name(node.kind()).to_string(), range(&node)))
            .collect();
        assert_eq!(found, [(kind.to_owned(), 0..source.len())], "{source}");
    }
}

/// The one statement of `source` with the nodes directly inside it, each as `Kind "text"`.
fn parts(source: &str) -> Vec<String> {
    let parsed = clean(source);
    let statement = parsed.syntax().first_child().expect("a statement");
    statement
        .children()
        .map(|node| {
            format!(
                "{} {:?}",
                parsed.kind_name(node.kind()),
                node.text().to_string()
            )
        })
        .collect()
}

/// The keywords directly inside the one statement of `source`.
fn keywords(source: &str) -> String {
    let statement = clean(source).syntax().first_child().expect("a statement");
    let tokens = statement
        .children_with_tokens()
        .filter_map(SyntaxElement::into_token);
    let words: Vec<_> = tokens
        .filter(|token| token.kind() == SyntaxKind::Keyword)
        .map(|token| token.text().to_owned())
        .collect();
    words.join(" ")
}

/// Every error of `source`, by kind and span.
fn errors(source: &str) -> Vec<(ParseErrorKind, Range<usize>)> {
    let postgres = postgres::dialect();
    if let Err(problem) = check_invariants(&postgres, source) {
        panic!("{source}: {problem}");
    }
    parse(source, &postgres)
        .errors()
        .iter()
        .map(|error| {
            let span = error.span();
            let span = usize::from(span.start())..usize::from(span.end());
            (error.kind().clone(), span)
        })
        .collect()
}

/// `source` has one error: `expected` was needed where the text `at` stands, which `source` holds
/// once, or where the input ended if `at` is empty.
fn fails(source: &str, expected: Expectation, at: &str) {
    let found = errors(source);
    let [(kind, span)] = found.as_slice() else {
        panic!("{source}: {found:?}");
    };
    let (wanted, place) = match kind {
        ParseErrorKind::UnexpectedToken { expected, .. } => {
            let places: Vec<_> = source.match_indices(at).map(|(start, _)| start).collect();
            assert_eq!(places.len(), 1, "{source}: {at:?} says one place");
            (expected, places[0]..places[0] + at.len())
        }
        ParseErrorKind::UnexpectedEof { expected } => {
            assert_eq!(at, "", "{source}: input ended at {span:?}");
            (expected, source.len()..source.len())
        }
        other => panic!("{source}: {other:?}"),
    };
    assert_eq!((wanted, span), (&expected, &place), "{source}");
}

fn word(text: &str) -> Expectation {
    Expectation::Word(Word::other(text))
}

fn symbol(symbol: Symbol) -> Expectation {
    Expectation::Symbol(symbol)
}

fn one_of(words: &[&str]) -> Expectation {
    let words = words.iter().map(|word| Terminal::Word(Word::other(word)));
    Expectation::OneOf(words.collect())
}

fn named(what: &str) -> Expectation {
    Expectation::Named(what.into())
}

/// What stands after a complete statement.
fn statement_end() -> Expectation {
    Expectation::StatementEnd([Separator::Terminator(Symbol::Semicolon)].into())
}
