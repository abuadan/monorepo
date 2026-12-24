//! Recursive-descent grammar. The root is a list of statements ([`statement`]); a statement is a
//! form or a hook of the dialect, or a query.
//!
//! Nothing here knows a word of SQL: every construct is the dialect's, and so are the few words the
//! modules read around them (`Structure`). What is here is how constructs fit together, which every
//! dialect shares: statements, the terms of a query and the set operators between them, operator
//! precedence, names, types, the tables of a `FROM`, ordered clauses.
//!
//! Entry flow: root -> statements -> query -> set expression -> query terms. Failures are recovered
//! at statement, clause and list-item boundaries (see `Parser::guard`), so one error does not end
//! the parse.
//!
//! ## Who owns which node kind
//!
//! Every node kind the modules themselves emit is produced by exactly one of them, and each module
//! documents its productions in EBNF at the top of its file. `NODE_KIND_OWNERS` is that table in
//! code, and a test keeps it equal to what the grammar actually emits.
//!
//! | Module | Node kinds |
//! |---|---|
//! | `grammar.rs` | `Root` (and `Error`, from `Parser::guard`) |
//! | `statement.rs` | the statement list; a statement's node is its hook's or its form's |
//! | `query.rs` | `SetOperation` |
//! | `expr.rs` | `BinaryExpression`, `PrefixExpression`, `PostfixExpression`, `TernaryExpression`, `ColumnRef`, `CallExpr`, `ArgList`, `NullLiteral`, `TrueLiteral`, `FalseLiteral`, `BareCallExpr` |
//! | `from.rs` | `TableReference` |
//! | `name.rs` | `Path`, `NameRef`, `Name`, `Alias`, `DataType`, `UescapeClause` |
//! | `engine.rs` | none of its own: the node a dialect's rule names, by role or private name |
//! | `hooks.rs` | none of its own: the nodes a dialect's hooks open, private or core |
//!
//! Rule of thumb: add a module for a new production family, not for symmetry; split one when it
//! passes roughly 300 lines or mixes two families.

mod engine;
pub(crate) use engine::{
    hook_at, hook_at_bare_word, hook_at_literal, hook_at_nth, hook_at_number, hook_bump_literal,
    hook_bump_token_form, node_kind,
};
mod expr;
mod from;
mod hooks;
pub(crate) use hooks::{
    hook_alias, hook_at_data_type, hook_at_expr, hook_at_path_then, hook_at_query,
    hook_at_query_words, hook_clause_of, hook_clauses, hook_data_type, hook_name, hook_needs_call,
    hook_operand, hook_query, hook_query_body, hook_skip_item, hook_table_reference,
    hook_table_references,
};
mod name;
mod query;
mod statement;

use crate::parser::Parser;
use crate::{Event, Input, ParseError};
use chronicle_syntax::SyntaxKind;

/// Which module emits each node kind. Checked against the grammar by a test.
#[cfg(test)]
pub(crate) const NODE_KIND_OWNERS: &[(&str, &[SyntaxKind])] = &[
    ("grammar.rs", &[SyntaxKind::Root, SyntaxKind::Error]),
    ("query.rs", &[SyntaxKind::SetOperation]),
    (
        "expr.rs",
        &[
            SyntaxKind::BinaryExpression,
            SyntaxKind::PrefixExpression,
            SyntaxKind::PostfixExpression,
            SyntaxKind::TernaryExpression,
            SyntaxKind::ColumnRef,
            SyntaxKind::CallExpr,
            SyntaxKind::ArgList,
            SyntaxKind::NullLiteral,
            SyntaxKind::TrueLiteral,
            SyntaxKind::FalseLiteral,
            SyntaxKind::BareCallExpr,
        ],
    ),
    ("from.rs", &[SyntaxKind::TableReference]),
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
