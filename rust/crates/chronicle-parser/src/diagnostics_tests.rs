//! The diagnostics a parse produces: all of them in one pass, each with the fix a person would
//! make by hand.

use super::{Dialect, parse_with_recovery};
use chronicle_diagnostics::Diagnostic;

fn diagnose(source: &str) -> Vec<Diagnostic> {
    parse_with_recovery(source, &Dialect::standard())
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
