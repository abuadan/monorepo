//! Window functions, quantified comparisons, special calls and query tails.

use super::*;
use chronicle_dialects::{postgres, snowflake, sqlite};

fn std_kinds(source: &str) -> Vec<SyntaxKind> {
    kinds_in(&parse(source, &ansi::dialect()).into_result().unwrap())
}

#[test]
fn over_takes_a_name_or_a_window_with_partition_order_and_frame() {
    let kinds = std_kinds(
        "SELECT sum(a) OVER (PARTITION BY b ORDER BY c ROWS BETWEEN 1 PRECEDING AND CURRENT ROW), \
         rank() OVER w FROM t WINDOW w AS (PARTITION BY b)",
    );
    assert_eq!(
        kinds
            .iter()
            .filter(|k| **k == SyntaxKind::WindowCallExpr)
            .count(),
        2
    );
    for kind in [
        SyntaxKind::WindowSpec,
        SyntaxKind::WindowFrame,
        SyntaxKind::WindowClause,
        SyntaxKind::NamedWindow,
        SyntaxKind::OrderByClause,
    ] {
        assert!(kinds.contains(&kind), "{kind:?} missing");
    }
}

#[test]
fn a_window_frame_needs_a_bound() {
    let error = first_error("SELECT sum(a) OVER (ROWS) FROM t", &ansi::dialect());
    assert!(error.expected().is_some(), "{error:?}");
}

#[test]
fn quantified_comparisons_take_a_subquery_or_an_expression() {
    for source in [
        "SELECT 1 WHERE a = ANY (SELECT b FROM t)",
        "SELECT 1 WHERE a > ALL (b)",
        "SELECT 1 WHERE a < SOME (SELECT 1)",
    ] {
        assert!(
            std_kinds(source).contains(&SyntaxKind::QuantifiedExpr),
            "{source}"
        );
    }
    // `UNION ALL` is still a set quantifier, not a quantified expression.
    assert!(!std_kinds("SELECT 1 UNION ALL SELECT 2").contains(&SyntaxKind::QuantifiedExpr));
}

#[test]
fn exists_with_a_query_is_no_call_in_any_dialect() {
    for dialect in [
        ansi::dialect(),
        postgres::dialect(),
        snowflake::dialect(),
        sqlite::dialect(),
    ] {
        for source in ["SELECT EXISTS (SELECT 1)", "SELECT exists(SELECT 1)"] {
            let kinds = kinds_in(&parse(source, &dialect).into_result().unwrap());
            assert!(kinds.contains(&SyntaxKind::ExistsExpr), "{source}");
            assert!(!kinds.contains(&SyntaxKind::CallExpr), "{source}");
        }
    }
}

/// `<exists predicate>` holds a query and nothing else, and has no window.
#[test]
fn exists_takes_a_query_alone() {
    let a_query = || Expectation::Word(Keyword::Select.into());
    let the_end = || Expectation::Named("the end of the expression".into());
    for (source, found, expected, span) in [
        ("SELECT EXISTS (1)", FoundToken::Number, a_query(), 15..16),
        (
            "SELECT EXISTS ()",
            FoundToken::Symbol(Symbol::RParen),
            a_query(),
            15..16,
        ),
        (
            "SELECT EXISTS (SELECT 1) OVER w",
            FoundToken::Keyword(Keyword::Over.into()),
            the_end(),
            25..29,
        ),
    ] {
        let error = first_error(source, &ansi::dialect());
        let kind = ParseErrorKind::UnexpectedToken { found, expected };
        assert_eq!(*error.kind(), kind, "{source}");
        assert_eq!(error.span(), text_range(span.start, span.end), "{source}");
    }
}

#[test]
fn a_quoted_exists_is_a_function() {
    for source in ["SELECT \"exists\"(SELECT 1)", "SELECT \"EXISTS\"(1)"] {
        let kinds = std_kinds(source);
        assert!(kinds.contains(&SyntaxKind::CallExpr), "{source}");
        assert!(!kinds.contains(&SyntaxKind::ExistsExpr), "{source}");
    }
}

#[test]
fn keyword_argument_calls_are_special_calls_and_plain_names_stay_names() {
    for source in [
        "SELECT trim(a)",
        "SELECT trim(BOTH 'x' FROM a)",
        "SELECT trim(LEADING FROM a)",
        "SELECT substring(a FROM 2 FOR 3)",
        "SELECT substring(a, 2, 3)",
        "SELECT position('x' IN a)",
        "SELECT overlay(a PLACING 'x' FROM 2 FOR 1)",
    ] {
        assert!(
            std_kinds(source).contains(&SyntaxKind::SpecialCallExpr),
            "{source}"
        );
    }
    // Without the parenthesis it is an ordinary column.
    assert!(!std_kinds("SELECT trim FROM t").contains(&SyntaxKind::SpecialCallExpr));
}

#[test]
fn order_by_and_limit_after_a_parenthesised_query_belong_to_the_query() {
    for source in [
        "(SELECT 1 UNION SELECT 2) ORDER BY 1 LIMIT 3",
        "SELECT 1 UNION (SELECT 2) ORDER BY 1",
    ] {
        let tree = parse(source, &ansi::dialect())
            .into_result()
            .unwrap()
            .syntax();
        let query = tree
            .descendants()
            .find(|n| n.kind() == SyntaxKind::Query)
            .unwrap();
        assert!(
            query
                .children()
                .any(|n| n.kind() == SyntaxKind::OrderByClause),
            "{source}"
        );
    }
    // After a bare SELECT the select keeps its clauses, as before.
    let tree = parse("SELECT 1 ORDER BY 1", &ansi::dialect())
        .into_result()
        .unwrap()
        .syntax();
    let select = tree
        .descendants()
        .find(|n| n.kind() == SyntaxKind::Select)
        .unwrap();
    assert!(
        select
            .children()
            .any(|n| n.kind() == SyntaxKind::OrderByClause)
    );
}

// DML and DDL.
