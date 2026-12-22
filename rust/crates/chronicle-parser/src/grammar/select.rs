//! SELECT productions.
//!
//! ```text
//! select      = "SELECT" [ "DISTINCT" | "ALL" ] select_list [from_clause] dialect_clauses
//! select_list = select_item ("," select_item)*
//! select_item = "*" | path "." "*" | expr [ alias ]        a dialect's `* EXCEPT (a)` is an expr form
//! ```
//!
//! One `Select` node holds the select list and every clause. `from_clause` is owned by `from.rs`
//! and the clauses after it by `engine.rs`, which interprets what the dialect's spec declares (the
//! ANSI `WHERE`, `GROUP BY`, ... and a dialect's own, such as `QUALIFY`). `expr` is owned by
//! `expr.rs`.
//!
//! Each select item and each clause is parsed under a recovery guard, so a mistake in one is
//! reported and skipped and the rest of the `SELECT` still parses.

use super::{engine, expr, from, name, query};
use crate::keywords::Keyword;
use crate::parser::{Parser, Recover};
use crate::{Expectation, NamePosition, ParseError};
use chronicle_lexer::TokenKind;
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_select(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::Select);
    parser.expect_keyword(Keyword::Select)?;
    if parser.at_keyword(Keyword::Distinct) || parser.at_keyword(Keyword::All) {
        parser.bump_keyword();
    }
    parse_list(parser);
    let from = if parser.at_keyword(Keyword::From) {
        parser.peek().map(|token| token.span)
    } else {
        None
    };
    if from.is_some() {
        parser.guard(Recover::Clause, at_clause_boundary, from::parse_from);
    }
    engine::parse_clauses(parser, parser.syntax().select_clauses(), from);
    parser.finish();
    Ok(())
}

/// Whether the next token ends what is being parsed in a `SELECT`: the end of the statement, a set
/// operator, or the start of a clause (an ANSI one or the dialect's).
pub(super) fn at_clause_boundary(parser: &Parser<'_>) -> bool {
    engine::at_terminator(parser)
        || query::at_set_operator(parser)
        || engine::at_select_clause(parser)
}

/// Whether the next tokens are `name {. name} . *`, as in `t.*` or `schema.t.*`.
fn at_qualified_star(parser: &Parser<'_>) -> bool {
    let mut offset = 0;
    loop {
        if !parser
            .nth(offset)
            .is_some_and(|token| parser.is_name(token))
        {
            return false;
        }
        if !parser
            .nth(offset + 1)
            .is_some_and(|token| token.kind() == TokenKind::Dot)
        {
            return false;
        }
        match parser.nth(offset + 2) {
            Some(token) if token.kind() == TokenKind::Star => return true,
            _ => offset += 2,
        }
    }
}

fn parse_list(parser: &mut Parser<'_>) {
    parser.start(SyntaxKind::SelectList);
    loop {
        parser.guard_item(
            Recover::Item,
            |parser| parser.at_kind(SyntaxKind::Comma),
            at_clause_boundary,
            parse_item,
        );
        if !parser.at_kind(SyntaxKind::Comma) {
            break;
        }
        parser.bump();
    }
    parser.finish();
}

fn parse_item(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::SelectItem);
    // A form the dialect declares (`* EXCEPT (a)`) wins over the bare `*`, but only if it matches
    // in full.
    if parser
        .peek()
        .is_some_and(|token| token.kind() == TokenKind::Star)
        && engine::expression_form_at(parser).is_none()
    {
        parser.bump();
    } else if at_qualified_star(parser) {
        parser.start(SyntaxKind::QualifiedStar);
        name::parse_path(parser, NamePosition::Table)?;
        parser.bump(); // the dot
        parser.bump(); // the star
        parser.finish();
    } else if expr::at_expr_start(parser) {
        expr::parse_expr(parser)?;
        name::parse_opt_alias(parser)?;
    } else {
        return Err(parser.error_with_help(
            Expectation::SelectItem,
            "In SQL, the SELECT list supplies values to return, commonly column references or expressions; a nested SELECT may also appear as an item.",
        ));
    }
    parser.finish();
    Ok(())
}
