//! Recursive-descent grammar for Chronicle's currently supported query statements.
//!
//! This is not yet a dispatcher for all SQL statements. `CREATE`, `ALTER`,
//! `UPDATE`, and other statement families are not parsed here.
//!
//! Entry flow: query statement -> query -> optional WITH -> query expression
//! -> query primary -> SELECT core or parenthesized query.
//!
//! ## Who owns which node kind
//!
//! Every node kind the grammar emits is produced by exactly one module, and each module documents
//! its productions in EBNF at the top of its file. `NODE_KIND_OWNERS` is that table in code, and a
//! test keeps it equal to what the grammar actually emits.
//!
//! | Module | Node kinds |
//! |---|---|
//! | `grammar.rs` | `Root`, `Error` |
//! | `query.rs` | `QueryStatement`, `WithClause`, `CommonTableExpression`, `QueryExpression`, `QueryPrimary`, `ParenthesizedQuery` |
//! | `select.rs` | `SelectStatement`, `SelectCore`, `SelectList`, `SelectItem` |
//! | `expr.rs` | `BinaryExpression`, `PrefixExpression`, `PostfixExpression`, `ParenthesizedExpression` |
//! | `engine.rs` | the node of each clause a dialect declares (`WindowFilterClause` and `TableSource` for the two roles, or a dialect's private kind) |
//! | `from.rs` | `FromClause`, `TableReference` |
//!
//! Rule of thumb: add a module for a new production family, not for symmetry; split one when it
//! passes roughly 300 lines or mixes two families.

mod engine;
mod expr;
mod from;
mod query;
mod select;

use crate::parser::{Parser, lexical_error};
use crate::{Event, Expectation, Input, ParseError};
use chronicle_syntax::SyntaxKind;

/// Which module emits each node kind. Checked against the grammar by a test.
#[cfg(test)]
pub(crate) const NODE_KIND_OWNERS: &[(&str, &[SyntaxKind])] = &[
    ("grammar.rs", &[SyntaxKind::Root, SyntaxKind::Error]),
    (
        "query.rs",
        &[
            SyntaxKind::QueryStatement,
            SyntaxKind::WithClause,
            SyntaxKind::CommonTableExpression,
            SyntaxKind::QueryExpression,
            SyntaxKind::QueryPrimary,
            SyntaxKind::ParenthesizedQuery,
        ],
    ),
    (
        "select.rs",
        &[
            SyntaxKind::SelectStatement,
            SyntaxKind::SelectCore,
            SyntaxKind::SelectList,
            SyntaxKind::SelectItem,
        ],
    ),
    (
        "expr.rs",
        &[
            SyntaxKind::BinaryExpression,
            SyntaxKind::PrefixExpression,
            SyntaxKind::PostfixExpression,
            SyntaxKind::ParenthesizedExpression,
        ],
    ),
    // Emitted for the clauses a dialect declares: the kind comes from the dialect's spec.
    (
        "engine.rs",
        &[SyntaxKind::WindowFilterClause, SyntaxKind::TableSource],
    ),
    (
        "from.rs",
        &[SyntaxKind::FromClause, SyntaxKind::TableReference],
    ),
];

pub(super) fn parse_with_recovery(input: &Input<'_>) -> (Vec<Event>, Vec<ParseError>) {
    let mut p = Parser::new(input);
    p.start(SyntaxKind::Root);
    match query::parse_query_statement(&mut p) {
        Err(err) => {
            p.errors.push(err);
            consume_remaining_as_error(&mut p);
        }
        Ok(()) if p.peek().is_some() => {
            let err = p.error(Expectation::EndOfInput);
            p.errors.push(err);
            consume_remaining_as_error(&mut p);
        }
        Ok(()) => {}
    }
    // Close any unclosed inner nodes left open by an early Err return
    // before closing the Root node.
    let mut depth = 0usize;
    for event in &p.events {
        match event {
            Event::Start(_) => depth += 1,
            Event::Finish => depth = depth.saturating_sub(1),
            Event::Token { .. } => {}
        }
    }
    while depth > 1 {
        p.finish();
        depth -= 1;
    }
    p.finish();
    (p.events, p.errors)
}

/// Put every remaining token into one `Error` node, reporting each lexical error exactly once.
///
/// Tokens with lexical errors are consumed like any other, so their bytes stay in the tree and
/// the loop always makes progress. No node is started when nothing remains.
fn consume_remaining_as_error(p: &mut Parser<'_>) {
    if p.peek().is_none() {
        return;
    }
    p.start(SyntaxKind::Error);
    while let Some(token) = p.peek() {
        // The token the grammar failed on was already reported by `Parser::error`.
        if let Some(err) = lexical_error(token)
            && p.errors.last().map(|last| last.span()) != Some(err.span())
        {
            p.errors.push(err);
        }
        p.bump();
    }
    p.finish();
}
