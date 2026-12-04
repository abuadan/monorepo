//! The statement list and what a statement is.
//!
//! ```text
//! root      = { ";" | statement [ ";" ] }
//! statement = a form the dialect declares (the standard one: CREATE ... AS query) | query
//! ```
//!
//! A file is a list of statements separated by semicolons; the semicolons are children of the root,
//! not of the statements, and an empty statement (`;;`) is allowed. A statement that fails is
//! reported and skipped up to the next `;`, so one mistake does not hide the statements after it.
//! The statements a dialect declares are interpreted by [`super::engine`]; a query is the one
//! statement the core grammar owns.
//!
//! Termination: every iteration of the loop consumes a token (a `;`, or the statement, or the
//! tokens skipped by recovery, which always skips at least the token that failed).

use super::{engine, query};
use crate::parser::{Parser, Recover};
use crate::{Expectation, ParseError};
use chronicle_syntax::SyntaxKind;

/// Parse every statement of the file into the open root node.
pub(super) fn parse_statements(parser: &mut Parser<'_>) {
    while parser.peek().is_some() {
        if parser.at_kind(SyntaxKind::Semicolon) {
            parser.bump();
            continue;
        }
        parser.guard(Recover::Statement, at_statement_end, parse_statement);
        match parser.peek() {
            None => {}
            Some(_) if parser.at_kind(SyntaxKind::Semicolon) => parser.bump(),
            // Something follows a complete statement without a separator: report it and skip
            // to the next statement.
            Some(_) => parser.guard(Recover::Statement, at_statement_end, |parser| {
                Err(parser.error(Expectation::StatementEnd))
            }),
        }
    }
}

fn at_statement_end(parser: &Parser<'_>) -> bool {
    parser.at_kind(SyntaxKind::Semicolon)
}

fn parse_statement(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    if engine::parse_statement_form(parser)? {
        return Ok(());
    }
    if query::at_query_start(parser) {
        return query::parse_query(parser);
    }
    Err(parser.error(Expectation::Statement))
}
