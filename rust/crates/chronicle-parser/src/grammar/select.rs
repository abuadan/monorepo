//! SELECT statement and clause productions.

use crate::ParseError;
use crate::parser::Parser;
use chronicle_lexer::TokenKind;
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_select_statement<'src, I: crate::TokenSource<'src>>(
    parser: &mut Parser<'src, I>,
) -> Result<(), ParseError> {
    parser.start(SyntaxKind::SelectStatement);
    parse_core(parser)?;
    parse_extension_clauses(parser)?;
    parser.finish();
    Ok(())
}

fn parse_core<'src, I: crate::TokenSource<'src>>(
    parser: &mut Parser<'src, I>,
) -> Result<(), ParseError> {
    parser.start(SyntaxKind::SelectCore);
    parser.expect_keyword("SELECT")?;
    parse_list(parser)?;
    parser.bump_trivia()?;
    if parser.at_keyword("FROM")? {
        parse_from(parser)?;
    }
    parser.finish();
    Ok(())
}

fn parse_list<'src, I: crate::TokenSource<'src>>(
    parser: &mut Parser<'src, I>,
) -> Result<(), ParseError> {
    parser.start(SyntaxKind::SelectList);
    loop {
        parser.bump_trivia()?;
        parser.start(SyntaxKind::SelectItem);
        match parser.peek()? {
            Some(token) if token.kind() == TokenKind::Star || parser.is_name_or_literal(token) => {
                parser.bump();
            }
            _ => {
                return Err(parser.error_with_help(
                    "a select item",
                    "In SQL, the SELECT list supplies values to return, commonly column references or expressions; a nested SELECT may also appear as an item.",
                ));
            }
        }
        parser.finish();
        parser.bump_trivia()?;
        if !parser.at_kind(SyntaxKind::Comma)? {
            break;
        }
        parser.bump();
    }
    parser.finish();
    Ok(())
}

fn parse_from<'src, I: crate::TokenSource<'src>>(
    parser: &mut Parser<'src, I>,
) -> Result<(), ParseError> {
    parser.start(SyntaxKind::FromClause);
    parser.expect_keyword("FROM")?;
    parser.bump_trivia()?;
    parser.start(SyntaxKind::TableReference);
    match parser.peek()? {
        Some(token) if parser.is_name(token) => {
            parser.bump();
        }
        Some(token) if token.kind() == TokenKind::Custom && token.text.starts_with('@') => {
            parser.start(SyntaxKind::StageReference);
            parser.bump();
            parser.finish();
        }
        Some(token) if token.kind() == TokenKind::LParen => {
            super::query::parse_parenthesized_query(parser)?
        }
        _ => return Err(parser.error("a table reference")),
    }
    parser.finish();
    parser.finish();
    Ok(())
}

/// Dialect clause seam, deliberately after the core SELECT grammar.
/// QUALIFY is a small wiring example, not the final extension API.
fn parse_extension_clauses<'src, I: crate::TokenSource<'src>>(
    parser: &mut Parser<'src, I>,
) -> Result<(), ParseError> {
    parser.bump_trivia()?;
    if parser.at_keyword("QUALIFY")? {
        parser.start(SyntaxKind::QualifyClause);
        parser.bump();
        parser.bump_trivia()?;
        match parser.peek()? {
            Some(token) if parser.is_name_or_literal(token) => {
                parser.bump();
            }
            _ => return Err(parser.error("an expression")),
        }
        parser.finish();
    }
    Ok(())
}
