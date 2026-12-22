//! `WITH` and column lists.

use super::*;

#[test]
fn a_cte_may_name_its_columns_and_carry_a_materialization_hint() {
    let d = ansi::dialect();
    let found = kinds_of(
        "WITH c (a, b) AS MATERIALIZED (SELECT 1, 2), e AS NOT MATERIALIZED (SELECT 3) SELECT 1",
        &d,
        &[SyntaxKind::CteColumnList, SyntaxKind::CommonTableExpression],
    );
    let kinds: Vec<_> = found.iter().map(|(k, _)| *k).collect();
    assert_eq!(
        kinds,
        [
            SyntaxKind::CommonTableExpression,
            SyntaxKind::CteColumnList,
            SyntaxKind::CommonTableExpression
        ]
    );
    assert_eq!(found[1].1, "(a, b)");
    // Every column and the CTE itself are definitions.
    let names = kinds_of(
        "WITH c (a, b) AS (SELECT 1, 2) SELECT 1",
        &d,
        &[SyntaxKind::Name],
    );
    assert_eq!(
        names.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>(),
        ["c", "a", "b"]
    );
    // The hint words are keyword tokens in the tree.
    let root = parse("WITH c AS NOT MATERIALIZED (SELECT 1) SELECT 1", &d)
        .into_result()
        .unwrap()
        .syntax();
    let keyword_texts: Vec<_> = root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == SyntaxKind::Keyword)
        .map(|t| t.text().to_owned())
        .collect();
    assert!(
        keyword_texts.contains(&"MATERIALIZED".to_owned()),
        "{keyword_texts:?}"
    );
}

#[test]
fn a_cte_column_list_reports_what_is_missing() {
    let d = ansi::dialect();
    assert_eq!(
        first_error("WITH c (a, ) AS (SELECT 1) SELECT 1", &d).expected(),
        Some(&Expectation::Name(
            chronicle_authoring::NamePosition::Column
        ))
    );
    assert_eq!(
        first_error("WITH c (a AS (SELECT 1) SELECT 1", &d).expected(),
        Some(&Expectation::Symbol(Symbol::RParen))
    );
    assert_eq!(
        first_error("WITH c AS NOT (SELECT 1) SELECT 1", &d).expected(),
        Some(&Expectation::Symbol(Symbol::LParen))
    );
}

// Statements, CST shape and recovery.
