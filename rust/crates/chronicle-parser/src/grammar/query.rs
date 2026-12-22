//! How this module models SQL queries, and why.
//!
//! ## What SQL calls a query
//!
//! A SQL query describes a table of result rows. In the ANSI SQL grammar, a *query expression*
//! may begin with a `WITH` clause and is followed by a *query expression body*. That body can
//! combine query terms with set operators such as `UNION`, `INTERSECT`, and `EXCEPT`. A query
//! term/primary supplies the operands: commonly a `SELECT` query specification, or a parenthesized
//! query expression ([grammar reference](https://jakewheat.github.io/sql-overview/sql-1999-grammar.html)).
//!
//! A query is only one kind of SQL statement. `CREATE ... AS` and other commands are statements too
//! but are not query expressions and cannot be operands of `UNION`. The statement list and the
//! choice between a query and the statements a dialect declares live in [`super::statement`]; this
//! module owns row-producing query structure.
//!
//! ## Chronicle's query grammar
//!
//! ```text
//! query              = [with_clause] set_expression
//! with_clause        = "WITH" ["RECURSIVE"] cte ("," cte)*
//! cte                = name [ "(" name {"," name} ")" ] "AS" [ [ "NOT" ] "MATERIALIZED" ] "(" query ")"
//! set_expression     = operand (set_operator ["ALL" | "DISTINCT"] set_expression)*   by precedence
//! operand            = select | parenthesized_query | a query term of the dialect
//! parenthesized_query = "(" query ")"
//! set_operator       = a word the dialect declares (ANSI: "UNION" | "EXCEPT", then the tighter
//!                      "INTERSECT"; each level is left-associative)
//! ```
//!
//! The tree is as shallow as the grammar allows: `Query` holds an optional `WithClause` and then the
//! body, which is a `Select`, a `ParenthesizedQuery`, or a `SetOperation`: the operands of one
//! level's chain with the operators between them, in order (M20-15).
//! A lone `SELECT` has no wrapper. A `ParenthesizedQuery` is the same node whether it is a query
//! term, a subquery in `FROM` or a CTE body; the parent gives it meaning. A subquery used as a value,
//! in `x IN (SELECT 1)` or `(SELECT 1) + 1`, is an expression: `expr.rs` makes it a `SubqueryExpr`
//! with the same content.
//!
//! ## Why the recursive-descent shape
//!
//! Each function corresponds to a meaningful grammar rule or choice between rules, rather than to an
//! individual keyword, and emits Rowan-building events as it consumes tokens. Expression precedence
//! lives in [`super::expr`], driven by the dialect's operator table. Set operators come from the dialect: two
//! levels by default, written as data, because ANSI SQL fixes them.

use super::{engine, name, select};
use crate::error::Delimiter;
use crate::keywords::Keyword;
use crate::parser::Parser;
use crate::{NamePosition, ParseError};
use chronicle_syntax::SyntaxKind;

/// The binding powers of the set operator at the next token, from the dialect's table.
fn set_operator_at(p: &Parser<'_>) -> Option<(u8, u8)> {
    let operators = p.syntax().set_operators();
    operators
        .words()
        .find(|word| p.nth_is_word(0, word.text()))
        .and_then(|word| operators.binding(word))
}

/// Whether the next token is a set operator.
pub(super) fn at_set_operator(p: &Parser<'_>) -> bool {
    set_operator_at(p).is_some()
}

/// Whether the next tokens can begin a query.
pub(super) fn at_query_start(p: &Parser<'_>) -> bool {
    p.at_kind(SyntaxKind::LParen) || at_query_words(p, 0)
}

/// Whether the words `offset` tokens ahead begin a query, which tells a subquery apart from an
/// expression in parentheses.
pub(super) fn at_query_words(p: &Parser<'_>, offset: usize) -> bool {
    p.nth_is_keyword(offset, Keyword::With)
        || p.nth_is_keyword(offset, Keyword::Select)
        || engine::at_query_term(p, offset)
}

pub(super) fn parse_query(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::Query);
    if p.at_keyword(Keyword::With) {
        parse_with_clause(p)?;
    }
    parse_set_expression(p, 0)?;
    engine::parse_query_tail(p);
    p.finish();
    Ok(())
}

fn parse_with_clause(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::WithClause);
    p.expect_keyword(Keyword::With)?;
    if p.at_keyword(Keyword::Recursive) {
        p.bump_keyword();
    }
    loop {
        parse_cte(p)?;
        if !p.at_kind(SyntaxKind::Comma) {
            break;
        }
        p.bump();
    }
    p.finish();
    Ok(())
}

fn parse_cte(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::CommonTableExpression);
    name::parse_name(p, NamePosition::CteName)?;
    if p.at_kind(SyntaxKind::LParen) {
        parse_cte_columns(p)?;
    }
    p.expect_keyword(Keyword::As)?;
    // `[NOT] MATERIALIZED` is a hint, a keyword here whether or not the dialect reserves it.
    if p.nth_is_word(0, "NOT") && p.nth_is_word(1, "MATERIALIZED") {
        p.bump_as(SyntaxKind::Keyword);
        p.bump_as(SyntaxKind::Keyword);
    } else if p.nth_is_word(0, "MATERIALIZED") {
        p.bump_as(SyntaxKind::Keyword);
    }
    parse_parenthesized_query(p)?;
    p.finish();
    Ok(())
}

/// `( name {, name} )`: the names of a CTE's columns, each a definition.
fn parse_cte_columns(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::CteColumnList);
    p.delimited(Delimiter::Parenthesis, |p| {
        name::parse_name(p, NamePosition::Column)?;
        while p.at_kind(SyntaxKind::Comma) {
            p.bump();
            name::parse_name(p, NamePosition::Column)?;
        }
        Ok(())
    })?;
    p.finish();
    Ok(())
}

/// Operands joined by set operators, grouped by precedence. Every level is left-associative, and
/// a chain on one level is one flat `SetOperation` holding its operands and operators in order
/// (`a UNION b EXCEPT c` is one node with three operands), so a tree's depth does not grow with a
/// chain's length (M20-15). A tighter level inside it is a `SetOperation` of its own.
fn parse_set_expression(p: &mut Parser<'_>, min_bp: u8) -> Result<(), ParseError> {
    p.nested(|p| {
        let start = p.checkpoint();
        parse_set_operand(p)?;
        // The level of the flat node that wraps everything since `start`, if one does. Each
        // operator found here binds no tighter than the last (a tighter one was taken by the
        // operand before it), so a new node is built only for a looser level, at most once per
        // level.
        let mut chain: Option<u8> = None;
        while let Some((left, right)) = set_operator_at(p) {
            if left < min_bp {
                break;
            }
            let joins = chain == Some(left) && p.reopen_last();
            p.bump_as(SyntaxKind::SetOperator);
            if p.at_keyword(Keyword::All) || p.at_keyword(Keyword::Distinct) {
                p.bump_keyword();
            }
            parse_set_expression(p, right)?;
            if joins {
                p.finish();
            } else {
                p.start_at(start, SyntaxKind::SetOperation);
                chain = Some(left);
            }
        }
        Ok(())
    })
}

fn parse_set_operand(p: &mut Parser<'_>) -> Result<(), ParseError> {
    if p.at_kind(SyntaxKind::LParen) {
        return parse_parenthesized_query(p);
    }
    if engine::parse_query_term(p)? {
        return Ok(());
    }
    select::parse_select(p)
}

pub(super) fn parse_parenthesized_query(p: &mut Parser<'_>) -> Result<(), ParseError> {
    bracketed_query(p, SyntaxKind::ParenthesizedQuery)
}

/// `( query )` where an expression stands: a value, not a query term, so it has a kind of its own
/// and is an operand like any other expression.
pub(super) fn parse_subquery_expr(p: &mut Parser<'_>) -> Result<(), ParseError> {
    bracketed_query(p, SyntaxKind::SubqueryExpr)
}

fn bracketed_query(p: &mut Parser<'_>, kind: SyntaxKind) -> Result<(), ParseError> {
    p.start(kind);
    p.delimited(Delimiter::Parenthesis, parse_query)?;
    p.finish();
    Ok(())
}
