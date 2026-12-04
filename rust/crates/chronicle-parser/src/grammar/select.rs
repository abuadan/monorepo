//! SELECT statement and clause productions.
//!
//! ```text
//! select_statement = select_core [extension_clause]
//! select_core      = "SELECT" select_list [from_clause]
//! select_list      = select_item ("," select_item)*
//! select_item      = "*" | name | number | string
//! extension_clause = qualify_clause                    (a dialect seam, see W9a)
//! qualify_clause   = "QUALIFY" (name | number | string)
//! ```
//!
//! `from_clause` is owned by `from.rs`. Expressions replace the `select_item` and `qualify_clause`
//! operands with W6.

use crate::keywords::Keyword;
use crate::parser::Parser;
use crate::{Expectation, ParseError};
use chronicle_lexer::TokenKind;
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_select_statement(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::SelectStatement);
    parse_core(parser)?;
    parse_extension_clauses(parser)?;
    parser.finish();
    Ok(())
}

fn parse_core(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::SelectCore);
    parser.expect_keyword(Keyword::Select)?;
    parse_list(parser)?;
    if parser.at_keyword("FROM") {
        super::from::parse_from(parser)?;
    }
    parser.finish();
    Ok(())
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

/// Dialect clause seam, deliberately after the core SELECT grammar.
/// QUALIFY is a small wiring example, not the final extension API.
fn parse_extension_clauses(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    if parser.at_keyword("QUALIFY") {
        parser.start(SyntaxKind::QualifyClause);
        parser.bump();
        match parser.peek() {
            Some(token) if parser.is_name_or_literal(token) => {
                parser.bump_name_or_literal();
            }
            _ => return Err(parser.error(Expectation::Expression)),
        }
        parser.finish();
    }
    Ok(())
}
