//! The statement list and what a statement is.
//!
//! ```text
//! root      = { terminator | batch_line | statement [ terminator | batch_line ] }
//! statement = a form or a hook of the dialect | query
//! ```
//!
//! A file is a list of statements separated by what the dialect enables (`Separator`): terminators
//! such as `;`, and batch lines such as T-SQL's `GO`. The separators are children of the root, not
//! of the statements, and an empty statement (`;;`) is allowed. A statement that fails is reported
//! and skipped up to the next separator, so one mistake does not hide the statements after it. A
//! batch line ends everything before it: the parser shows no token past it until this module steps
//! over it. "`;`" below stands for any terminator. Stray punctuation where a statement should start
//! (`SELECT 1; ) SELECT 2`) is skipped only up to the next `;` or word that starts a statement, so
//! the statement after it is still parsed. A statement that starts with a word nobody declares
//! (`GRANT SELECT ...`) is an unknown statement and is skipped to the `;` whole, since a keyword
//! inside it does not start a new statement. The statements a dialect declares are interpreted by
//! [`super::engine`]; a query, whose terms are the dialect's too, is a statement by itself.
//!
//! A statement that goes on with a construct the dialect lists as not supported yet is given up
//! there (D93): the productions unwind as at the end of input, and what is left of the statement is
//! skipped here, with no error but its lexical ones.
//!
//! Termination: every iteration of the loop consumes a token (a `;`, or the statement, or the
//! tokens skipped by recovery, which always skips at least the token that failed).

use super::{engine, query};
use crate::operator_form::Word;
use crate::parser::{Parser, Recover};
use crate::{Expectation, ParseError};

/// Parse every statement of the file into the open root node.
pub(super) fn parse_statements(parser: &mut Parser<'_>) {
    loop {
        parse_batch(parser);
        if !parser.bump_batch_line() {
            break;
        }
    }
}

/// Parse the statements up to the next batch separator or the end of input.
fn parse_batch(parser: &mut Parser<'_>) {
    while parser.peek().is_some() {
        if engine::eat_terminator(parser) {
            continue;
        }
        parser.begin_statement();
        parse_one(parser);
        parser.end_statement(engine::at_terminator);
    }
}

/// Parse a statement and what ends it, or skip what stands where one should start.
fn parse_one(parser: &mut Parser<'_>) {
    if !at_statement_start(parser) && !parser.at_word() {
        parser.guard(
            Recover::Statement,
            |parser| engine::at_terminator(parser) || at_statement_start(parser),
            |parser| Err(expected_statement(parser)),
        );
        return;
    }
    parser.guard(Recover::Statement, engine::at_terminator, parse_statement);
    match parser.peek() {
        None => {}
        Some(_) if engine::eat_terminator(parser) => {}
        // Something follows a complete statement without a separator: report it and skip to the
        // next statement.
        Some(_) => parser.guard(Recover::Statement, engine::at_terminator, |parser| {
            let separators = parser.syntax().separators();
            Err(parser.error(Expectation::StatementEnd(separators.into())))
        }),
    }
}

/// Whether a statement the dialect knows begins at the next tokens.
fn at_statement_start(parser: &Parser<'_>) -> bool {
    engine::at_statement_form(parser) || query::at_query_start(parser)
}

fn parse_statement(parser: &mut Parser<'_>) -> Result<(), ParseError> {
    if engine::parse_statement_form(parser)? {
        return Ok(());
    }
    if query::at_query_start(parser) {
        return query::parse_query(parser);
    }
    Err(expected_statement(parser))
}

/// How many statements an error names as examples.
const STATEMENT_EXAMPLES: usize = 3;

/// The error where a statement was needed, with words the dialect's own begin with: its query
/// terms' first, then its query hook's and its other statements'.
fn expected_statement(parser: &Parser<'_>) -> ParseError {
    let mut examples: Vec<Word> = Vec::new();
    for word in parser.syntax().statement_words() {
        if examples.len() == STATEMENT_EXAMPLES {
            break;
        }
        if !examples.contains(word) {
            examples.push(word.clone());
        }
    }
    parser.error(Expectation::Statement(examples.into()))
}
