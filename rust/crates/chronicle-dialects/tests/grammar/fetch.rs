//! `OFFSET ... ROWS` and `FETCH FIRST ... ROWS`, the standard's own `LIMIT`.

use crate::nodes;
use chronicle_authoring::{Dialect, SyntaxKind, SyntaxNode, parse};
use chronicle_dialects::{ansi, postgres, snowflake, sqlite};

#[track_caller]
fn assert_parses(source: &str, dialect: &Dialect) {
    let parsed = parse(source, dialect);
    assert!(
        parsed.errors().is_empty(),
        "{source}: {:?}",
        parsed.errors()
    );
}

fn clauses(source: &str) -> Vec<SyntaxNode> {
    let parsed = parse(source, &ansi::dialect());
    assert!(
        parsed.errors().is_empty(),
        "{source}: {:?}",
        parsed.errors()
    );
    let nodes = parsed.syntax().descendants();
    nodes
        .filter(|node| node.kind() == SyntaxKind::FetchClause)
        .collect()
}

#[test]
fn every_form_is_one_clause() {
    for clause in [
        "FETCH FIRST ROW ONLY",
        "FETCH NEXT ROWS ONLY",
        "FETCH FIRST 1 ROW ONLY",
        "FETCH NEXT 5 ROWS ONLY",
        "FETCH FIRST 5 ROWS WITH TIES",
        "FETCH FIRST 5 PERCENT ROWS ONLY",
        "FETCH NEXT 5 PERCENT ROW WITH TIES",
        "FETCH FIRST (1 + 2) ROWS ONLY",
        "OFFSET 1 ROW",
        "OFFSET 2 ROWS",
        "OFFSET 2 ROWS FETCH NEXT 5 ROWS ONLY",
        "OFFSET 2 ROWS FETCH FIRST 10 PERCENT ROWS WITH TIES",
    ] {
        for query in [
            "SELECT 1",
            "SELECT a FROM t",
            "SELECT a FROM t WHERE b ORDER BY a",
            "SELECT 1 UNION SELECT 2",
            "(SELECT 1)",
            "(SELECT 1) UNION (SELECT 2) ORDER BY 1",
        ] {
            let source = format!("{query} {clause}");
            let found = clauses(&source);
            assert_eq!(found.len(), 1, "{source}");
            assert_eq!(found[0].text().to_string(), clause, "{source}");
        }
    }
}

/// It is a clause of the `SELECT` it follows, and of the query after brackets, as `LIMIT` is.
#[test]
fn it_stands_where_limit_does() {
    let parent = |source: &str| {
        let [clause] = clauses(source).try_into().unwrap();
        SyntaxNode::parent(&clause).unwrap().kind()
    };
    assert_eq!(parent("SELECT 1 FETCH FIRST ROW ONLY"), SyntaxKind::Select);
    assert_eq!(parent("(SELECT 1) FETCH FIRST ROW ONLY"), SyntaxKind::Query);
    assert_eq!(
        parent("SELECT a FROM (SELECT 1 OFFSET 1 ROW) x"),
        SyntaxKind::Select
    );
}

#[test]
fn limit_with_an_offset_keeps_its_tree() {
    let source = "SELECT a FROM t LIMIT 1 OFFSET 2";
    let parsed = parse(source, &ansi::dialect());
    assert!(parsed.errors().is_empty());
    assert_eq!(
        nodes(&parsed, SyntaxKind::LimitClause),
        ["LIMIT 1 OFFSET 2"]
    );
    assert!(clauses(source).is_empty());
}

#[test]
fn a_part_left_out_is_an_error() {
    for source in [
        "SELECT a FROM t FETCH FIRST",
        "SELECT a FROM t FETCH FIRST 1",
        "SELECT a FROM t FETCH FIRST 1 ROWS",
        "SELECT a FROM t FETCH FIRST 1 ROWS WITH",
        "SELECT a FROM t FETCH FIRST 1 PERCENT",
        "SELECT a FROM t FETCH 1 ROWS ONLY",
        "SELECT a FROM t OFFSET 1",
        "SELECT a FROM t OFFSET ROWS",
        "SELECT a FROM t FETCH FIRST 1 ROWS ONLY OFFSET 1 ROWS",
        "SELECT a FROM t FETCH FIRST 1 ROWS ONLY ORDER BY a",
        // One of the two states how many rows, not both.
        "SELECT a FROM t LIMIT 1 FETCH FIRST 1 ROWS ONLY",
        "SELECT a FROM t LIMIT 1 OFFSET 1 ROWS",
        "SELECT a FROM t LIMIT 1 OFFSET 1 FETCH FIRST 1 ROWS ONLY",
        "(SELECT a FROM t) LIMIT 1 FETCH FIRST 1 ROWS ONLY",
        "SELECT a FROM t FETCH FIRST 1 ROWS ONLY LIMIT 1",
    ] {
        let parsed = parse(source, &ansi::dialect());
        assert!(!parsed.errors().is_empty(), "{source}");
    }
}

/// `OFFSET` and `FETCH` begin the clause, so neither is an alias without `AS`. Both are still names.
#[test]
fn offset_and_fetch_are_still_names() {
    for source in [
        "SELECT offset, fetch FROM t",
        "SELECT a AS offset, b AS fetch FROM offset AS fetch",
        "SELECT offset FROM t OFFSET offset ROWS",
        "CREATE TABLE offset (fetch int)",
    ] {
        assert_parses(source, &ansi::dialect());
    }
    for source in ["SELECT a FROM t offset", "SELECT a fetch FROM t"] {
        let parsed = parse(source, &ansi::dialect());
        assert!(!parsed.errors().is_empty(), "{source}");
    }
}

#[track_caller]
fn assert_one_clause(source: &str, dialect: &Dialect) {
    assert_parses(source, dialect);
    let found = nodes(&parse(source, dialect), SyntaxKind::FetchClause);
    assert_eq!(found.len(), 1, "{}: {source}", dialect.name());
}

/// The sources `dialect` accepts, of those it must reject.
fn accepted<'s>(sources: &[&'s str], dialect: &Dialect) -> Vec<&'s str> {
    let errors = |source: &str| parse(source, dialect).errors().len();
    let sources = sources.iter().copied();
    sources.filter(|source| errors(source) == 0).collect()
}

/// PostgreSQL's documentation of `SELECT`: the count can be left out, and is a constant, a
/// parameter or in brackets. It has no `PERCENT`.
#[test]
fn postgres_has_its_documented_forms_alone() {
    for source in [
        "SELECT a FROM t FETCH FIRST ROW ONLY",
        "SELECT a FROM t FETCH NEXT 5 ROWS ONLY",
        "SELECT a FROM t FETCH FIRST $1 ROWS ONLY",
        "SELECT a FROM t FETCH FIRST +5 ROWS ONLY",
        "SELECT a FROM t FETCH FIRST (1 + 2) ROWS ONLY",
        "SELECT a FROM t FETCH FIRST (SELECT 2) ROWS ONLY",
        "SELECT a FROM t ORDER BY a FETCH FIRST 5 ROWS WITH TIES",
        "SELECT a FROM t OFFSET 1 ROW",
        "SELECT a FROM t OFFSET (1 + 2) ROWS FETCH NEXT ROW ONLY",
        "SELECT 1 UNION SELECT 2 FETCH FIRST ROW ONLY",
        "(SELECT 1) OFFSET $1 ROWS FETCH FIRST ROW ONLY",
    ] {
        assert_one_clause(source, &postgres::dialect());
    }
    let rejected = [
        "SELECT a FROM t FETCH FIRST 5 PERCENT ROWS ONLY",
        "SELECT a FROM t FETCH FIRST 5 PERCENT ROWS WITH TIES",
        "(SELECT a FROM t) FETCH FIRST 5 PERCENT ROWS ONLY",
        "SELECT a FROM t FETCH FIRST 1 + 2 ROWS ONLY",
        "SELECT a FROM t FETCH FIRST (1) + 2 ROWS ONLY",
        "SELECT a FROM t OFFSET 1 + 2 ROWS",
        "SELECT a FROM t FETCH 5 ROWS ONLY",
        "SELECT a FROM t FETCH FIRST 5 ONLY",
        "SELECT a FROM t FETCH FIRST 5 ROWS",
        "SELECT a FROM t FETCH FIRST 5 ROWS WITH",
        "SELECT a FROM t LIMIT 1 FETCH FIRST 1 ROW ONLY",
    ];
    assert_eq!(accepted(&rejected, &postgres::dialect()), [""; 0]);
}

/// Snowflake's documentation of `LIMIT / FETCH`: the count is a constant and must be written, and
/// every word but `FETCH` can be left out. It has neither `PERCENT` nor `WITH TIES`.
#[test]
fn snowflake_has_its_documented_forms_alone() {
    for source in [
        "SELECT a FROM t FETCH FIRST 5 ROWS ONLY",
        "SELECT a FROM t FETCH NEXT 1 ROW ONLY",
        "SELECT a FROM t FETCH 5",
        "SELECT a FROM t FETCH 5 ROWS",
        "SELECT a FROM t FETCH FIRST 5",
        "SELECT a FROM t FETCH NEXT 5 ONLY",
        "SELECT a FROM t FETCH NULL",
        "SELECT a FROM t OFFSET 2 ROWS FETCH NEXT 5 ROWS ONLY",
        "SELECT a FROM t OFFSET 2 FETCH 5",
        "SELECT 1 UNION SELECT 2 FETCH 1",
        "(SELECT 1) OFFSET NULL ROW FETCH 1 ROW",
    ] {
        assert_one_clause(source, &snowflake::dialect());
    }
    let rejected = [
        "SELECT a FROM t FETCH FIRST 5 PERCENT ROWS ONLY",
        "SELECT a FROM t FETCH 5 PERCENT",
        "SELECT a FROM t FETCH FIRST 5 ROWS WITH TIES",
        "SELECT a FROM t FETCH FIRST 5 PERCENT ROWS WITH TIES",
        "(SELECT a FROM t) FETCH FIRST 5 ROWS WITH TIES",
        "SELECT a FROM t FETCH FIRST ROW ONLY",
        "SELECT a FROM t FETCH",
        "SELECT a FROM t FETCH FIRST (1 + 2) ROWS ONLY",
        "SELECT a FROM t FETCH FIRST 1 + 2 ROWS ONLY",
        "SELECT a FROM t FETCH FIRST b ROWS ONLY",
        "SELECT a FROM t OFFSET 2 ROWS",
        "SELECT a FROM t OFFSET b ROWS FETCH 5",
        "SELECT a FROM t FETCH 1.5",
        "SELECT a FROM t FETCH 1e3 ROWS",
        "SELECT a FROM t FETCH .5",
        "SELECT a FROM t FETCH 5.",
        "SELECT a FROM t FETCH -1",
        "SELECT a FROM t FETCH '5'",
        "SELECT a FROM t OFFSET 1.5 FETCH 5",
        "SELECT a FROM t LIMIT 1 FETCH 1",
    ];
    assert_eq!(accepted(&rejected, &snowflake::dialect()), [""; 0]);
}

#[test]
fn sqlite_has_none() {
    let rejected = [
        "SELECT a FROM t FETCH FIRST 1 ROWS ONLY",
        "SELECT a FROM t OFFSET 1 ROWS",
        "SELECT a FROM t OFFSET 1 ROWS FETCH NEXT ROW ONLY",
    ];
    assert_eq!(accepted(&rejected, &sqlite::dialect()), [""; 0]);
}

/// Each error: where it is, its code and what it says.
fn errors(source: &str, dialect: &Dialect) -> Vec<String> {
    let parsed = parse(source, dialect);
    let errors = parsed.errors().iter();
    errors
        .map(|error| {
            let code = error.code().as_str().replace("chronicle::parse::", "");
            format!("{:?} {code}: {error}", error.span())
        })
        .collect()
}

/// A clause that can begin in several ways is called by the one that was written.
#[test]
fn a_message_names_the_clause_as_it_was_written() {
    for (source, expected) in [
        (
            "SELECT a FROM t FETCH FIRST 1 ROW ONLY LIMIT 1",
            "39..44 clause_out_of_order: the `LIMIT` clause must come before `FETCH FIRST`",
        ),
        (
            "SELECT a FROM t FETCH NEXT 1 ROW ONLY ORDER BY a",
            "38..43 clause_out_of_order: the `ORDER BY` clause must come before `FETCH NEXT`",
        ),
        (
            "SELECT a FROM t OFFSET 1 ROW ORDER BY a",
            "29..34 clause_out_of_order: the `ORDER BY` clause must come before `OFFSET`",
        ),
        (
            "SELECT a FROM t FETCH FIRST ROW ONLY FETCH NEXT ROW ONLY",
            "37..42 duplicate_clause: the `FETCH NEXT` clause appears more than once",
        ),
    ] {
        for dialect in [ansi::dialect(), postgres::dialect()] {
            assert_eq!(errors(source, &dialect), [expected], "{source}");
        }
    }
    assert_eq!(
        errors("SELECT a FROM t FETCH 5 FETCH 5", &snowflake::dialect()),
        ["24..29 duplicate_clause: the `FETCH` clause appears more than once"]
    );
}

#[test]
fn errors_of_ansi_say_what_was_needed() {
    for (source, expected) in [
        (
            "SELECT a FROM t FETCH 1 ROWS ONLY",
            "22..23 unexpected_token: expected one of `FIRST`, `NEXT`, found a number",
        ),
        (
            "SELECT a FROM t FETCH FIRST",
            "27..27 unexpected_eof: expected an expression, found end of input",
        ),
        (
            "SELECT a FROM t FETCH FIRST 1 ONLY",
            "30..34 unexpected_token: expected one of `ROW`, `ROWS`, found keyword `ONLY`",
        ),
        (
            "SELECT a FROM t FETCH FIRST 1 PERCENT ONLY",
            "38..42 unexpected_token: expected one of `ROW`, `ROWS`, found keyword `ONLY`",
        ),
        (
            "SELECT a FROM t FETCH FIRST 1 ROWS",
            "34..34 unexpected_eof: expected one of `ONLY`, `WITH`, found end of input",
        ),
        (
            "SELECT a FROM t FETCH FIRST 1 ROWS WITH",
            "39..39 unexpected_eof: expected keyword `TIES`, found end of input",
        ),
        (
            "SELECT a FROM t OFFSET 1",
            "24..24 unexpected_eof: expected one of `ROW`, `ROWS`, found end of input",
        ),
        (
            "SELECT a FROM t OFFSET 1 ROWS FETCH",
            "35..35 unexpected_eof: expected one of `FIRST`, `NEXT`, found end of input",
        ),
        // One of the two states how many rows, not both.
        (
            "SELECT a FROM t LIMIT 1 FETCH FIRST 1 ROWS ONLY",
            "24..29 unexpected_token: expected the end of the query, found keyword `FETCH`",
        ),
        (
            "SELECT a FROM t LIMIT 1 OFFSET 1 FETCH FIRST 1 ROWS ONLY",
            "33..38 unexpected_token: expected the end of the query, found keyword `FETCH`",
        ),
        (
            "(SELECT a FROM t) LIMIT 1 FETCH FIRST 1 ROWS ONLY",
            "26..31 unexpected_token: expected the end of the query, found keyword `FETCH`",
        ),
    ] {
        assert_eq!(errors(source, &ansi::dialect()), [expected], "{source}");
    }
}

#[test]
fn errors_of_postgres_say_what_was_needed() {
    for (source, expected) in [
        (
            "SELECT a FROM t FETCH FIRST b ROWS ONLY",
            "28..29 unexpected_token: expected a literal, found `b`",
        ),
        (
            "SELECT a FROM t FETCH FIRST -b ROWS ONLY",
            "29..30 unexpected_token: expected a number, found `b`",
        ),
        (
            "SELECT a FROM t FETCH FIRST 5 PERCENT ROWS ONLY",
            "30..37 unexpected_token: expected one of `ROW`, `ROWS`, found keyword `PERCENT`",
        ),
        (
            "SELECT a FROM t FETCH FIRST 1 + 2 ROWS ONLY",
            "30..31 unexpected_token: expected one of `ROW`, `ROWS`, found `+`",
        ),
        (
            "SELECT a FROM t OFFSET 1",
            "24..24 unexpected_eof: expected one of `ROW`, `ROWS`, found end of input",
        ),
        (
            "SELECT a FROM t FETCH FIRST ROW",
            "31..31 unexpected_eof: expected one of `ONLY`, `WITH`, found end of input",
        ),
        (
            "SELECT a FROM t LIMIT 1 FETCH FIRST ROW ONLY",
            "24..29 unexpected_token: expected the end of the query, found keyword `FETCH`",
        ),
    ] {
        assert_eq!(errors(source, &postgres::dialect()), [expected], "{source}");
    }
}

#[test]
fn errors_of_snowflake_say_what_was_needed() {
    for (source, expected) in [
        (
            "SELECT a FROM t FETCH",
            "21..21 unexpected_eof: expected a whole number, found end of input",
        ),
        (
            "SELECT a FROM t FETCH FIRST ROW ONLY",
            "28..31 unexpected_token: expected a whole number, found keyword `ROW`",
        ),
        (
            "SELECT a FROM t FETCH 1.5",
            "22..25 unexpected_token: expected a whole number, found a number",
        ),
        (
            "SELECT a FROM t FETCH -1",
            "22..23 unexpected_token: expected a whole number, found `-`",
        ),
        (
            "SELECT a FROM t OFFSET 2 ROWS",
            "29..29 unexpected_eof: expected keyword `FETCH`, found end of input",
        ),
        (
            "SELECT a FROM t FETCH 5 PERCENT",
            "24..31 unexpected_token: expected `;` or end of input, found keyword `PERCENT`",
        ),
        (
            "SELECT a FROM t FETCH 5 ROWS WITH TIES",
            "29..33 unexpected_token: expected `;` or end of input, found keyword `WITH`",
        ),
        (
            "SELECT a FROM t LIMIT 1 FETCH 1",
            "24..29 unexpected_token: expected the end of the query, found keyword `FETCH`",
        ),
    ] {
        assert_eq!(
            errors(source, &snowflake::dialect()),
            [expected],
            "{source}"
        );
    }
}

/// `OFFSET 2` needs its `ROWS`. The `FETCH FIRST` after it belongs to the same clause, so it is no
/// second one.
#[test]
fn an_offset_without_rows_is_one_error() {
    for dialect in [ansi::dialect(), postgres::dialect()] {
        for source in [
            "SELECT a FROM t OFFSET 2 FETCH FIRST 5 ROWS ONLY",
            "SELECT a FROM t OFFSET 2 FETCH NEXT ROW ONLY",
        ] {
            assert_eq!(
                errors(source, &dialect),
                ["25..30 unexpected_token: expected one of `ROW`, `ROWS`, found keyword `FETCH`"],
                "{source}"
            );
        }
        // One that does appear twice is still called so.
        for (source, twice) in [
            (
                "SELECT a FROM t OFFSET 2 FETCH FIRST 5 ROWS ONLY FETCH NEXT ROW ONLY",
                "49..54 duplicate_clause: the `FETCH NEXT` clause appears more than once",
            ),
            (
                "SELECT a FROM t OFFSET 2 OFFSET 3 ROWS",
                "25..31 duplicate_clause: the `OFFSET` clause appears more than once",
            ),
            (
                "SELECT a FROM t FETCH FIRST 1 FETCH NEXT 1 ROW ONLY",
                "30..35 duplicate_clause: the `FETCH NEXT` clause appears more than once",
            ),
        ] {
            let errors = errors(source, &dialect);
            assert_eq!(errors.len(), 2, "{source}: {errors:?}");
            assert_eq!(errors[1], twice, "{source}");
        }
    }
}
