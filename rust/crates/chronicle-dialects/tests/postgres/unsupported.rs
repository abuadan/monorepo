//! What Postgres has and the dialect does not read yet (D93): a warning, never a syntax error.

use super::*;

/// The constructs `source` is warned about, each with the source it covers; fails on any other
/// error.
fn warnings(source: &str) -> Vec<(String, &str)> {
    errors(source)
        .into_iter()
        .map(|(kind, span)| match kind {
            ParseErrorKind::NotSupportedYet { construct, dialect } => {
                assert_eq!(&*dialect, "postgres");
                (construct.to_string(), &source[span])
            }
            other => panic!("{source}: {other:?}"),
        })
        .collect()
}

#[test]
fn each_locking_clause_is_not_supported_yet() {
    for clause in [
        "FOR UPDATE",
        "FOR NO KEY UPDATE",
        "FOR SHARE",
        "FOR KEY SHARE",
    ] {
        for source in [
            format!("SELECT a FROM t {clause}"),
            format!("SELECT a FROM t WHERE a = 1 ORDER BY a LIMIT 1 {clause} OF t NOWAIT"),
            format!("SELECT * FROM (SELECT a FROM t {clause}) x WHERE a"),
            format!("SELECT (SELECT a FROM t {clause}), b FROM t"),
            format!("INSERT INTO u SELECT a FROM t {clause}"),
            format!("CREATE TABLE u AS SELECT a FROM t {clause} SKIP LOCKED"),
        ] {
            assert_eq!(warnings(&source), [(clause.to_owned(), clause)], "{source}");
        }
    }
}

#[test]
fn the_statement_after_it_is_read() {
    let source = "SELECT a FROM t FOR UPDATE; SELECT 1";
    assert_eq!(warnings(source).len(), 1);
    let parsed = parse(source, &postgres::dialect());
    let last = parsed.syntax().last_child().expect("a statement");
    assert_eq!(last.text(), "SELECT 1");
}

#[test]
fn another_word_after_for_is_a_syntax_error() {
    for source in [
        "SELECT a FROM t FOR",
        "SELECT a FROM t FOR KEY UPDATE",
        "SELECT a FROM t FOR NO UPDATE",
        "SELECT a FROM t FORM UPDATE",
        "SELECT a FROM t WHERE FOR UPDATE",
        "FOR UPDATE",
    ] {
        let found = errors(source);
        assert!(!found.is_empty(), "{source}");
        let is_warning =
            |(kind, _): &(_, _)| matches!(kind, ParseErrorKind::NotSupportedYet { .. });
        assert!(!found.iter().any(is_warning), "{source}: {found:?}");
    }
}
