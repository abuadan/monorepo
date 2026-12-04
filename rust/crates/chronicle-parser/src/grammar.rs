//! Recursive-descent grammar for Chronicle's currently supported query statements.
//!
//! This is not yet a dispatcher for all SQL statements. `CREATE`, `ALTER`,
//! `UPDATE`, and other statement families are not parsed here.
//!
//! Entry flow: query statement -> query -> optional WITH -> query expression
//! -> query primary -> SELECT core or parenthesized query.

mod query;
mod select;

use crate::parser::{Parser, lexical_error};
use crate::{Event, Expectation, Input, ParseError};
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_with_recovery(input: &Input<'_>) -> (Vec<Event>, Vec<ParseError>) {
    let mut p = Parser::new(input);
    p.start(SyntaxKind::Root);
    match query::parse_query_statement(&mut p) {
        Err(err) => {
            p.errors.push(err);
            consume_remaining_as_error(&mut p);
        }
        Ok(()) if p.peek().is_some() => {
            let err = p.error(Expectation::EndOfInput);
            p.errors.push(err);
            consume_remaining_as_error(&mut p);
        }
        Ok(()) => {}
    }
    // Close any unclosed inner nodes left open by an early Err return
    // before closing the Root node.
    let mut depth = 0usize;
    for event in &p.events {
        match event {
            Event::Start(_) => depth += 1,
            Event::Finish => depth = depth.saturating_sub(1),
            Event::Token { .. } => {}
        }
    }
    while depth > 1 {
        p.finish();
        depth -= 1;
    }
    p.finish();
    (p.events, p.errors)
}

/// Put every remaining token into one `Error` node, reporting each lexical error exactly once.
///
/// Tokens with lexical errors are consumed like any other, so their bytes stay in the tree and
/// the loop always makes progress. No node is started when nothing remains.
fn consume_remaining_as_error(p: &mut Parser<'_>) {
    if p.peek().is_none() {
        return;
    }
    p.start(SyntaxKind::Error);
    while let Some(token) = p.peek() {
        // The token the grammar failed on was already reported by `Parser::error`.
        if let Some(err) = lexical_error(token)
            && p.errors.last().map(|last| last.span()) != Some(err.span())
        {
            p.errors.push(err);
        }
        p.bump();
    }
    p.finish();
}
