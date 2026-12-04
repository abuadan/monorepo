//! FROM clause and table reference productions.
//!
//! ```text
//! from_clause     = "FROM" table_reference { "," table_reference | join }
//! join            = a form the dialect declares (standard: [NATURAL] [kind] JOIN table_reference [ON expr | USING (names)])
//! table_reference = ( dialect_source | path | parenthesized_query ) [ alias ]
//! dialect_source  = a form the dialect declares, such as the token "@stage"
//! ```
//!
//! `dialect_source` is interpreted by `engine.rs`. `parenthesized_query` is owned by `query.rs`; a subquery in `FROM` is the one place the SELECT
//! grammar calls back into the query grammar. The standard join form is declared by the dialect spec, so a dialect adds its own (`ASOF JOIN`).

use crate::keywords::Keyword;
use crate::parser::Parser;
use crate::{Expectation, NamePosition, ParseError};
use chronicle_lexer::TokenKind;
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_from(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::FromClause);
    parser.expect_keyword(Keyword::From)?;
    parse_table_reference(parser)?;
    // More tables, comma-separated or joined, in the order written.
    loop {
        if parser.at_kind(SyntaxKind::Comma) {
            parser.bump();
            parse_table_reference(parser)?;
        } else if !super::engine::parse_join(parser)? {
            break;
        }
    }
    parser.finish();
    Ok(())
}

/// One table in `FROM`: a name, a dialect form such as `@stage`, or a subquery.
pub(super) fn parse_table_reference(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    parser.start(SyntaxKind::TableReference);
    // A form the dialect declares wins over a name, but only if it matches in full.
    if !super::engine::parse_table_source(parser)? {
        match parser.peek() {
            Some(token) if parser.is_name(token) => {
                super::name::parse_path(parser, NamePosition::Table)?
            }
            Some(token) if token.kind() == TokenKind::LParen => {
                super::query::parse_parenthesized_query(parser)?
            }
            _ => return Err(parser.error(Expectation::TableReference)),
        }
    }
    super::name::parse_opt_alias(parser)?;
    parser.finish();
    Ok(())
}
