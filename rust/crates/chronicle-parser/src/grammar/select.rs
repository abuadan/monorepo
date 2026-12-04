//! SELECT statement and clause productions.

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
        parse_from(parser)?;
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

fn parse_from(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::FromClause);
    parser.expect_keyword(Keyword::From)?;
    parser.start(SyntaxKind::TableReference);
    match parser.peek() {
        Some(token) if parser.is_name(token) => {
            parser.bump_name();
        }
        Some(token) if token.kind() == TokenKind::Custom && token.text.starts_with('@') => {
            parser.start(SyntaxKind::StageReference);
            parser.bump();
            parser.finish();
        }
        Some(token) if token.kind() == TokenKind::LParen => {
            super::query::parse_parenthesized_query(parser)?
        }
        _ => return Err(parser.error(Expectation::TableReference)),
    }
    parser.finish();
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
