//! Window functions, quantified comparisons, special calls and query tails.

use super::*;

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
