//! Flat chains and the nesting limit.

use super::*;

/// The ranges of the nodes and tokens directly inside `node`, trivia left out.
fn child_ranges(node: &SyntaxNode) -> Vec<(SyntaxKind, TextRange)> {
    node.children_with_tokens()
        .filter(|child| !is_trivia_kind(child.kind()))
        .map(|child| (child.kind(), child.text_range()))
        .collect()
}

#[test]
fn a_left_associative_chain_is_one_flat_node_with_its_operands_at_their_exact_spans() {
    let parsed = parse("SELECT a + b + c", &ansi::dialect())
        .into_result()
        .unwrap();
    let chains: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::BinaryExpression)
        .collect();
    assert_eq!(chains.len(), 1, "one node for the whole chain");
    assert_eq!(chains[0].text_range(), text_range(7, 16));
    assert_eq!(
        child_ranges(&chains[0]),
        [
            (SyntaxKind::ColumnRef, text_range(7, 8)),
            (SyntaxKind::Operator, text_range(9, 10)),
            (SyntaxKind::ColumnRef, text_range(11, 12)),
            (SyntaxKind::Operator, text_range(13, 14)),
            (SyntaxKind::ColumnRef, text_range(15, 16)),
        ]
    );
}

#[test]
fn a_chain_of_set_operations_on_one_level_is_one_flat_node() {
    let source = "SELECT 1 UNION SELECT 2 INTERSECT SELECT 3 EXCEPT ALL SELECT 4";
    let parsed = parse(source, &ansi::dialect()).into_result().unwrap();
    let sets: Vec<_> = parsed
        .syntax()
        .descendants()
        .filter(|node| node.kind() == SyntaxKind::SetOperation)
        .collect();
    // The `UNION ... EXCEPT` chain, and the tighter `INTERSECT` inside it.
    assert_eq!(sets.len(), 2, "{sets:?}");
    assert_eq!(
        child_ranges(&sets[0]),
        [
            (SyntaxKind::Select, text_range(0, 8)),
            (SyntaxKind::SetOperator, text_range(9, 14)),
            (SyntaxKind::SetOperation, text_range(15, 42)),
            (SyntaxKind::SetOperator, text_range(43, 49)),
            (SyntaxKind::Keyword, text_range(50, 53)),
            (SyntaxKind::Select, text_range(54, 62)),
        ]
    );
}

#[test]
fn a_long_chain_builds_a_shallow_tree() {
    let source = format!("SELECT 1{}", " + 1".repeat(10_000));
    let parsed = parse(&source, &ansi::dialect()).into_result().unwrap();
    let deepest = parsed
        .syntax()
        .descendants()
        .map(|node| node.ancestors().count())
        .max()
        .unwrap();
    assert!(deepest < 10, "tree depth {deepest}");
}

#[test]
fn parentheses_past_the_nesting_limit_are_nesting_too_deep_at_the_parenthesis_too_deep() {
    let source = format!("SELECT {}1{}", "(".repeat(MAX_DEPTH), ")".repeat(MAX_DEPTH));
    let error = first_error(&source, &ansi::dialect());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::NestingTooDeep { limit: MAX_DEPTH }
    );
    // The query and the select item's expression take two levels, and each parenthesis two
    // more; the last `(` that fits is consumed at the limit, so the next one is too deep.
    let start = 7 + MAX_DEPTH / 2;
    assert_eq!(error.span(), text_range(start, start + 1));
}

#[test]
fn a_postfix_chain_past_the_nesting_limit_is_nesting_too_deep_at_the_operator_too_deep() {
    // Each `IS NULL` wraps everything before it: real nesting, though the parse is a loop.
    let source = format!("SELECT 1{}", " IS NULL".repeat(MAX_DEPTH));
    let error = first_error(&source, &ansi::dialect());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::NestingTooDeep { limit: MAX_DEPTH }
    );
    // Two levels for the query and the expression, then one per `IS NULL`.
    let start = 8 + 8 * (MAX_DEPTH - 2) + 1;
    assert_eq!(error.span(), text_range(start, start + 2));
}

#[test]
fn array_brackets_past_the_nesting_limit_are_nesting_too_deep() {
    let source = format!("SELECT CAST(1 AS INTEGER{})", "[]".repeat(MAX_DEPTH));
    let error = first_error(&source, &ansi::dialect());
    assert_eq!(
        error.kind(),
        &ParseErrorKind::NestingTooDeep { limit: MAX_DEPTH }
    );
}
