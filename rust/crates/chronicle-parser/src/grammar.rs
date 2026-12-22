//! Recursive-descent grammar. The root is a list of statements ([`statement`]); a statement is a
//! form the dialect declares (the ANSI one is `CREATE ... AS query`) or a query.
//!
//! Entry flow: root -> statements -> query -> optional WITH -> set expression -> SELECT or
//! parenthesized query. Failures are recovered at statement, clause and select-item boundaries (see
//! `Parser::guard`), so one error does not end the parse.
//!
//! ## Who owns which node kind
//!
//! Every node kind the grammar emits is produced by exactly one module, and each module documents
//! its productions in EBNF at the top of its file. `NODE_KIND_OWNERS` is that table in code, and a
//! test keeps it equal to what the grammar actually emits.
//!
//! | Module | Node kinds |
//! |---|---|
//! | `grammar.rs` | `Root` (and `Error`, from `Parser::guard`) |
//! | `statement.rs` | the statement list; a statement is a `Query` or a dialect form such as `CreateStatement` |
//! | `query.rs` | `Query`, `WithClause`, `CommonTableExpression`, `CteColumnList`, `SetOperation`, `ParenthesizedQuery` |
//! | `select.rs` | `Select`, `SelectList`, `SelectItem`, `QualifiedStar` |
//! | `expr.rs` | `BinaryExpression`, `PrefixExpression`, `PostfixExpression`, `ParenthesizedExpression`, `ColumnRef`, `TernaryExpression`, `CallExpr`, `ArgList`, `SubqueryExpr` |
//! | `engine.rs` | the node of each clause the dialect spec declares, core ones included (`WhereClause`, `GroupByClause`, `HavingClause`, `OrderByClause`, `LimitClause`, `SortItem`, `CastExpr`, `CaseExpr`, `WhenBranch`, `ExtractExpr`, `Wildcard`, `WindowFilterClause`, `TableSource`, or a dialect's private kind) |
//! | `hooks.rs` | none of its own: the nodes a dialect's hooks open, private or core |
//! | `from.rs` | `FromClause`, `TableReference` |
//! | `name.rs` | `Path`, `NameRef`, `Name`, `Alias`, `DataType` |
//!
//! Rule of thumb: add a module for a new production family, not for symmetry; split one when it
//! passes roughly 300 lines or mixes two families.

mod engine;
pub(crate) use engine::{hook_at, hook_at_bare_word, hook_at_number, hook_bump_literal, node_kind};
mod expr;
mod from;
mod hooks;
pub(crate) use hooks::{
    hook_clauses, hook_data_type, hook_name_path, hook_operand, hook_query, hook_table_reference,
};
mod name;
mod query;
mod select;
mod statement;

use crate::parser::Parser;
use crate::{Event, Input, ParseError};
use chronicle_syntax::SyntaxKind;

/// Which module emits each node kind. Checked against the grammar by a test.
#[cfg(test)]
pub(crate) const NODE_KIND_OWNERS: &[(&str, &[SyntaxKind])] = &[
    ("grammar.rs", &[SyntaxKind::Root, SyntaxKind::Error]),
    (
        "query.rs",
        &[
            SyntaxKind::Query,
            SyntaxKind::WithClause,
            SyntaxKind::CommonTableExpression,
            SyntaxKind::CteColumnList,
            SyntaxKind::SetOperation,
            SyntaxKind::ParenthesizedQuery,
        ],
    ),
    (
        "select.rs",
        &[
            SyntaxKind::Select,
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
            SyntaxKind::SubqueryExpr,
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
            SyntaxKind::UescapeClause,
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
            SyntaxKind::CreateStatement,
            SyntaxKind::SpecialCallExpr,
            SyntaxKind::QuantifiedExpr,
            SyntaxKind::IntervalExpr,
            SyntaxKind::TypedLiteralExpr,
            SyntaxKind::ArrayExpr,
            SyntaxKind::StructExpr,
            SyntaxKind::Wildcard,
            SyntaxKind::WildcardExcept,
            SyntaxKind::WildcardReplace,
            SyntaxKind::WindowCallExpr,
            SyntaxKind::WindowSpec,
            SyntaxKind::WindowFrame,
            SyntaxKind::WindowClause,
            SyntaxKind::NamedWindow,
            SyntaxKind::InsertStatement,
            SyntaxKind::UpdateStatement,
            SyntaxKind::DeleteStatement,
            SyntaxKind::MergeStatement,
            SyntaxKind::ValuesClause,
            SyntaxKind::ValuesRow,
            SyntaxKind::SetClause,
            SyntaxKind::Assignment,
            SyntaxKind::ReturningClause,
            SyntaxKind::MergeWhen,
            SyntaxKind::ColumnDef,
            SyntaxKind::Constraint,
            SyntaxKind::AlterStatement,
            SyntaxKind::AlterAction,
            SyntaxKind::DropStatement,
        ],
    ),
    (
        "from.rs",
        &[SyntaxKind::FromClause, SyntaxKind::TableReference],
    ),
];

/// Runs the grammar over `input` and returns the flat event list plus every parse error.
///
/// No tree is built here: [`crate::tree::build_tree`] consumes the events. The events always
/// describe one complete `Root`, because nodes an error left open are closed before returning.
pub(super) fn parse_events(input: &Input<'_>) -> (Vec<Event>, Vec<ParseError>) {
    let mut p = Parser::new(input);
    p.start(SyntaxKind::Root);
    statement::parse_statements(&mut p);
    // Close the nodes an early `Err` return left open, then the Root.
    while p.open_nodes() > 0 {
        p.finish();
    }
    p.into_parts()
}
