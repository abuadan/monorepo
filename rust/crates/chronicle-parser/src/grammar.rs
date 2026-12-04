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
//! | `query.rs` | `QueryStatement`, `WithClause`, `CommonTableExpression`, `CteColumnList`, `QueryExpression`, `QueryPrimary`, `ParenthesizedQuery` |
//! | `select.rs` | `SelectStatement`, `SelectCore`, `SelectList`, `SelectItem`, `QualifiedStar` |
//! | `expr.rs` | `BinaryExpression`, `PrefixExpression`, `PostfixExpression`, `ParenthesizedExpression`, `ColumnRef`, `TernaryExpression`, `CallExpr`, `ArgList` |
//! | `engine.rs` | the node of each clause the dialect spec declares, core ones included (`WhereClause`, `GroupByClause`, `HavingClause`, `OrderByClause`, `LimitClause`, `SortItem`, `CastExpr`, `CaseExpr`, `WhenBranch`, `ExtractExpr`, `WindowFilterClause`, `TableSource`, or a dialect's private kind) |
//! | `from.rs` | `FromClause`, `TableReference` |
//! | `name.rs` | `Path`, `NameRef`, `Name`, `Alias`, `DataType` |
//!
//! Rule of thumb: add a module for a new production family, not for symmetry; split one when it
//! passes roughly 300 lines or mixes two families.

mod engine;
mod expr;
mod from;
mod name;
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
            SyntaxKind::CteColumnList,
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
            SyntaxKind::QualifiedStar,
        ],
    ),
    (
        "expr.rs",
        &[
            SyntaxKind::BinaryExpression,
            SyntaxKind::PrefixExpression,
            SyntaxKind::PostfixExpression,
            SyntaxKind::ParenthesizedExpression,
            SyntaxKind::ColumnRef,
            SyntaxKind::TernaryExpression,
            SyntaxKind::CallExpr,
            SyntaxKind::ArgList,
        ],
    ),
    (
        "name.rs",
        &[
            SyntaxKind::Path,
            SyntaxKind::NameRef,
            SyntaxKind::Name,
            SyntaxKind::Alias,
            SyntaxKind::DataType,
        ],
    ),
    // Emitted for the clauses a dialect declares: the kind comes from the dialect's spec.
    (
        "engine.rs",
        &[
            SyntaxKind::WindowFilterClause,
            SyntaxKind::TableSource,
            SyntaxKind::WhereClause,
            SyntaxKind::GroupByClause,
            SyntaxKind::HavingClause,
            SyntaxKind::OrderByClause,
            SyntaxKind::LimitClause,
            SyntaxKind::SortItem,
            SyntaxKind::CastExpr,
            SyntaxKind::CaseExpr,
            SyntaxKind::WhenBranch,
            SyntaxKind::ExtractExpr,
            SyntaxKind::JoinClause,
            SyntaxKind::JoinOn,
            SyntaxKind::JoinUsing,
        ],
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
            p.report(err);
            consume_remaining_as_error(&mut p);
        }
        Ok(()) if p.peek().is_some() => {
            let err = p.error(Expectation::EndOfInput);
            p.report(err);
            consume_remaining_as_error(&mut p);
        }
        Ok(()) => {}
    }
    // Close the nodes an early `Err` return left open, then the Root.
    while p.open_nodes() > 0 {
        p.finish();
    }
    p.into_parts()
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
            && p.last_error().map(|last| last.span()) != Some(err.span())
        {
            p.report(err);
        }
        p.bump();
    }
    p.finish();
}
