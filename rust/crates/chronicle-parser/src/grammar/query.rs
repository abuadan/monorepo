//! How this module models SQL queries, and why.
//!
//! ## What SQL calls a query
//!
//! A SQL query describes a table of result rows. In the SQL standard grammar,
//! a *query expression* may begin with a `WITH` clause and is followed by a
//! *query expression body*. That body can combine query terms with set
//! operators such as `UNION`, `INTERSECT`, and `EXCEPT`. A query term/primary
//! supplies the operands: commonly a `SELECT` query specification, or a
//! parenthesized query expression. The `SELECT` specification then has its own
//! rules for the select list and table expression. The exact productions have
//! grown across standard editions; this overview follows the public SQL:1999
//! grammar's structure, not every detail of the current standard
//! ([grammar reference](https://jakewheat.github.io/sql-overview/sql-1999-grammar.html)).
//!
//! A query is only one kind of SQL statement. Commands such as `CREATE`,
//! `ALTER`, and `UPDATE` are statements too, but they are not query expressions
//! and cannot be used as operands of `UNION`, `INTERSECT`, or `EXCEPT`. The
//! parser entry point currently accepts query statements only; it does not yet
//! dispatch among all SQL statement families. In a later grammar, a general
//! statement dispatcher should select query, data-change, or schema-change
//! productions, while this module remains responsible for row-producing query
//! structure.
//!
//! ## Chronicle's current query-statement grammar
//!
//! This module implements a deliberately small slice of that structure:
//!
//! ```text
//! query_statement    = query [";"]
//! query              = [with_clause] query_expression
//! with_clause        = "WITH" ["RECURSIVE"] cte ("," cte)*
//! cte                = name [ "(" name {"," name} ")" ] "AS" [ [ "NOT" ] "MATERIALIZED" ] "(" query ")"
//! query_expression   = query_primary (set_operator ["ALL" | "DISTINCT"] query_primary)*
//! query_primary      = select_statement | parenthesized_query
//! parenthesized_query = "(" query ")"
//! set_operator       = "UNION" | "INTERSECT" | "EXCEPT"
//! ```
//!
//! `parse_query_statement` is the root entry for the supported statement
//! family. It accepts only `WITH`, `SELECT`, or a parenthesized query, then
//! calls `parse_query` with permission to consume the statement's optional
//! trailing semicolon. `CREATE`, `ALTER`, and `UPDATE` therefore fail at this
//! entry point today. Nested queries call `parse_query` without that
//! permission, so a semicolon cannot appear inside a CTE or parenthesized
//! query. `parse_with_clause` and `parse_cte` handle named query inputs.
//! `parse_query_expression` handles set-operation sequences;
//! `parse_query_primary` chooses between a SELECT production in
//! [`super::select`] and `parse_parenthesized_query`, which recursively reuses
//! `parse_query`.
//!
//! ## Why the recursive-descent shape
//!
//! Each function corresponds to a meaningful grammar rule or choice between
//! rules, rather than to an individual keyword. The functions share the
//! parser's cursor (which can look a few tokens ahead) and emit Rowan-building events as they consume
//! tokens. This makes the path from a grammar rule to its CST nodes explicit,
//! and lets nested queries use the same parser state without copying or
//! re-tokenizing input. It also keeps query structure separate from SELECT
//! clauses and from the parser's low-level cursor/event helpers.
//!
//! The tradeoff is that this structure is only clear while each function maps
//! to a real grammar boundary. Adding wrappers for every keyword would obscure
//! the grammar. Also, the current `query_expression` loop is intentionally
//! simpler than the standard's query-term hierarchy: it does not yet encode
//! set-operator precedence or grouping, and the current CTE and SELECT rules
//! omit many standard forms. This parser therefore must not claim full SQL
//! standard conformance. Expression precedence lives in [`super::expr`], driven by the dialect's
//! operator table rather than a function per operator.

use super::{name, select};
use crate::error::Delimiter;
use crate::keywords::Keyword;
use crate::parser::Parser;
use crate::{Expectation, NamePosition, ParseError};
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_query_statement(p: &mut Parser<'_>) -> Result<(), ParseError> {
    if !p.at_keyword(Keyword::With)
        && !p.at_keyword(Keyword::Select)
        && !p.at_kind(SyntaxKind::LParen)
    {
        return Err(p.error(Expectation::QueryStatement));
    }
    parse_query(p, true)
}

pub(super) fn parse_query(
    p: &mut Parser<'_>,
    statement_terminator: bool,
) -> Result<(), ParseError> {
    p.start(SyntaxKind::QueryStatement);
    if p.at_keyword(Keyword::With) {
        parse_with_clause(p)?;
    }
    parse_query_expression(p)?;
    if statement_terminator && p.at_kind(SyntaxKind::Semicolon) {
        p.bump();
    }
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

/// The keywords that combine two query primaries.
const SET_OPERATORS: [Keyword; 3] = [Keyword::Union, Keyword::Intersect, Keyword::Except];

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

fn parse_query_expression(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::QueryExpression);
    parse_query_primary(p)?;
    while SET_OPERATORS.iter().any(|&operator| p.at_keyword(operator)) {
        p.bump_as(SyntaxKind::SetOperator);
        if p.at_keyword(Keyword::All) || p.at_keyword(Keyword::Distinct) {
            p.bump();
        }
        parse_query_primary(p)?;
    }
    p.finish();
    Ok(())
}

fn parse_query_primary(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::QueryPrimary);
    if p.at_kind(SyntaxKind::LParen) {
        parse_parenthesized_query(p)?;
    } else {
        select::parse_select_statement(p)?;
    }
    p.finish();
    Ok(())
}

pub(super) fn parse_parenthesized_query(p: &mut Parser<'_>) -> Result<(), ParseError> {
    p.start(SyntaxKind::ParenthesizedQuery);
    p.delimited(Delimiter::Parenthesis, |p| parse_query(p, false))?;
    p.finish();
    Ok(())
}
