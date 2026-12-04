//! SELECT statement and clause productions.
//!
//! ```text
//! select_statement = select_core dialect_clauses
//! select_core      = "SELECT" select_list [from_clause]
//! select_list      = select_item ("," select_item)*
//! select_item      = "*" | expr
//! ```
//!
//! `from_clause` is owned by `from.rs` and `dialect_clauses` by `engine.rs`, which interprets the
//! clauses a dialect declares (for example `QUALIFY`). `expr` is owned by `expr.rs`.

use crate::keywords::Keyword;
use crate::parser::Parser;
use crate::{Expectation, ParseError};
use chronicle_lexer::{TextRange, TokenKind};
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_select_statement(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::SelectStatement);
    let from = parse_core(parser)?;
    super::engine::parse_select_clauses(parser, from)?;
    parser.finish();
    Ok(())
}

/// Parses `SELECT list [FROM ...]` and returns where the `FROM` clause began, if there was one.
fn parse_core(parser: &mut Parser<'_>) -> Result<Option<TextRange>, ParseError> {
    parser.start(SyntaxKind::SelectCore);
    parser.expect_keyword(Keyword::Select)?;
    parse_list(parser)?;
    let from = if parser.at_keyword(Keyword::From) {
        parser.peek().map(|token| token.span)
    } else {
        None
    };
    if from.is_some() {
        super::from::parse_from(parser)?;
    }
    parser.finish();
    Ok(from)
}

fn parse_list(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::SelectList);
    loop {
        parser.start(SyntaxKind::SelectItem);
        if parser
            .peek()
            .is_some_and(|token| token.kind() == TokenKind::Star)
        {
            parser.bump();
        } else if super::expr::at_expr_start(parser) {
            super::expr::parse_expr(parser)?;
        } else {
            return Err(parser.error_with_help(
                Expectation::SelectItem,
                "In SQL, the SELECT list supplies values to return, commonly column references or expressions; a nested SELECT may also appear as an item.",
            ));
        }
        parser.finish();
        if !parser.at_kind(SyntaxKind::Comma) {
            break;
        }
        parser.bump();
    }
    parser.finish();
    Ok(())
}
