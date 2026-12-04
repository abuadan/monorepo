//! How this module models SQL queries, and why.
//!
//! ## What SQL calls a query
//!
//! A SQL query describes a table of result rows. In the SQL standard grammar, a *query expression*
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
//! operand            = select | parenthesized_query
//! parenthesized_query = "(" query ")"
//! set_operator       = "UNION" | "EXCEPT"        (looser, left-associative)
//!                    | "INTERSECT"               (tighter, left-associative)
//! ```
//!
//! The tree is as shallow as the grammar allows: `Query` holds an optional `WithClause` and then the
//! body, which is a `Select`, a `ParenthesizedQuery`, or a `SetOperation { left, operator, right }`.
//! A lone `SELECT` has no wrapper. A parenthesized query is the same node whether it is a subquery or
//! a CTE body; the parent gives it meaning.
//!
//! ## Why the recursive-descent shape
//!
//! Each function corresponds to a meaningful grammar rule or choice between rules, rather than to an
//! individual keyword, and emits Rowan-building events as it consumes tokens. Expression precedence
//! lives in [`super::expr`], driven by the dialect's operator table. Set operators have two fixed
//! levels, written here as a small table, because the SQL standard fixes them.

use super::{name, select};
use crate::error::Delimiter;
use crate::keywords::Keyword;
use crate::parser::Parser;
use crate::{NamePosition, ParseError};
use chronicle_syntax::SyntaxKind;

/// A set operator with its binding power on each side, loosest first. `INTERSECT` binds tighter
/// than `UNION` and `EXCEPT`, as in the standard.
const SET_OPERATORS: [(Keyword, u8, u8); 3] = [
    (Keyword::Union, 1, 2),
    (Keyword::Except, 1, 2),
    (Keyword::Intersect, 3, 4),
];

fn set_operator_at(p: &Parser<'_>) -> Option<(u8, u8)> {
    SET_OPERATORS
        .iter()
        .find(|(keyword, ..)| p.at_keyword(*keyword))
        .map(|&(_, left, right)| (left, right))
}

/// Whether the next token is a set operator.
pub(super) fn at_set_operator(p: &Parser<'_>) -> bool {
    set_operator_at(p).is_some()
}

/// Whether the next tokens can begin a query.
pub(super) fn at_query_start(p: &Parser<'_>) -> bool {
    p.at_keyword(Keyword::With) || p.at_keyword(Keyword::Select) || p.at_kind(SyntaxKind::LParen)
}

pub(super) fn parse_query(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::Query);
    if p.at_keyword(Keyword::With) {
        parse_with_clause(p)?;
    }
    parse_set_expression(p, 0)?;
    p.finish();
    Ok(())
}

fn parse_with_clause(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::WithClause);
    p.expect_keyword(Keyword::With)?;
    if p.at_keyword(Keyword::Recursive) {
        p.bump();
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

/// Operands joined by set operators, grouped by precedence and left to right within a level.
fn parse_set_expression(p: &mut Parser<'_>, min_bp: u8) -> Result<(), ParseError> {
    p.nested(|p| {
        let start = p.checkpoint();
        parse_set_operand(p)?;
        while let Some((left, right)) = set_operator_at(p) {
            if left < min_bp {
                break;
            }
            p.bump_as(SyntaxKind::SetOperator);
            if p.at_keyword(Keyword::All) || p.at_keyword(Keyword::Distinct) {
                p.bump();
            }
            parse_set_expression(p, right)?;
            p.start_at(start, SyntaxKind::SetOperation);
        }
        Ok(())
    })
}

fn parse_set_operand(p: &mut Parser<'_>) -> Result<(), ParseError> {
    if p.at_kind(SyntaxKind::LParen) {
        parse_parenthesized_query(p)
    } else {
        select::parse_select(p)
    }
}

pub(super) fn parse_parenthesized_query(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::ParenthesizedQuery);
    p.delimited(Delimiter::Parenthesis, parse_query)?;
    p.finish();
    Ok(())
}
