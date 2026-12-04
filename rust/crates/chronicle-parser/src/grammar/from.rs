//! FROM clause and table reference productions.
//!
//! ```text
//! from_clause     = "FROM" table_reference
//! table_reference = name | stage_reference | parenthesized_query
//! stage_reference = a dialect token such as "@stage"
//! ```
//!
//! `parenthesized_query` is owned by `query.rs`; a subquery in `FROM` is the one place the SELECT
//! grammar calls back into the query grammar. Aliases, joins and comma-separated tables arrive
//! with W7.

use crate::keywords::Keyword;
use crate::parser::Parser;
use crate::{Expectation, ParseError};
use chronicle_lexer::TokenKind;
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_from(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::FromClause);
    parser.expect_keyword(Keyword::From)?;
    parse_table_reference(parser)?;
    parser.finish();
    Ok(())
}

/// One table in `FROM`: a name, a dialect form such as `@stage`, or a subquery.
pub(super) fn parse_table_reference(parser: &mut Parser<'_>) -> Result<(), ParseError> {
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
    Ok(())
}
