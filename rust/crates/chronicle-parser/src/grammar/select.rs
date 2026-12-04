//! SELECT statement and clause productions.
//!
//! ```text
//! select_statement = select_core dialect_clauses
//! select_core      = "SELECT" select_list [from_clause]
//! select_list      = select_item ("," select_item)*
//! select_item      = "*" | name | number | string
//! ```
//!
//! `from_clause` is owned by `from.rs` and `dialect_clauses` by `clauses.rs`, which interprets the
//! clauses a dialect declares (for example `QUALIFY`). Expressions replace the `select_item`
//! operand with W6.

use crate::keywords::Keyword;
use crate::parser::Parser;
use crate::{Expectation, ParseError};
use chronicle_lexer::{TextRange, TokenKind};
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_select_statement(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::SelectStatement);
    let from = parse_core(parser)?;
    super::clauses::parse_select_clauses(parser, from)?;
    parser.finish();
    Ok(())
}

/// Parses `SELECT list [FROM ...]` and returns where the `FROM` clause began, if there was one.
fn parse_core(parser: &mut Parser<'_>) -> Result<Option<TextRange>, ParseError> {
    parser.start(SyntaxKind::SelectCore);
    parser.expect_keyword(Keyword::Select)?;
    parse_list(parser)?;
    let from = parser
        .peek()
        .filter(|_| parser.at_keyword("FROM"))
        .map(|token| token.span);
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
        match parser.peek() {
            Some(token) if token.kind() == TokenKind::Star || parser.is_name_or_literal(token) => {
                parser.bump_name_or_literal();
            }
            _ => {
                return Err(parser.error_with_help(
                    Expectation::SelectItem,
                    "In SQL, the SELECT list supplies values to return, commonly column references or expressions; a nested SELECT may also appear as an item.",
                ));
            }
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
