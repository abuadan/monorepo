//! Recursive-descent grammar for Chronicle's currently supported query statements.
//!
//! This is not yet a dispatcher for all SQL statements. `CREATE`, `ALTER`,
//! `UPDATE`, and other statement families are not parsed here.
//!
//! Entry flow: query statement -> query -> optional WITH -> query expression
//! -> query primary -> SELECT core or parenthesized query.

mod query;
mod select;

use crate::parser::Parser;
use crate::{Event, ParseError, TokenSource};
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_with_recovery<'src, I: TokenSource<'src>>(
    input: I,
) -> (Vec<Event<'src>>, Vec<ParseError>) {
    Parser::new(input).parse_recovering()
}

impl<'src, I: TokenSource<'src>> Parser<'src, I> {
    fn parse_recovering(mut self) -> (Vec<Event<'src>>, Vec<ParseError>) {
        self.start(SyntaxKind::Root);
        if let Err(err) = query::parse_query_statement(&mut self) {
            self.errors.push(err);
            self.consume_remaining_as_error();
        } else {
            match self.bump_trivia() {
                Ok(()) => match self.peek() {
                    Ok(Some(token)) => {
                        self.errors.push(ParseError::expected(
                            "end of input",
                            token.span,
                            Some(token.text),
                        ));
                        self.consume_remaining_as_error();
                    }
                    Ok(None) => {}
                    Err(err) => {
                        self.errors.push(err);
                        self.consume_remaining_as_error();
                    }
                },
                Err(err) => {
                    self.errors.push(err);
                    self.consume_remaining_as_error();
                }
            }
        }
        // Close any unclosed inner nodes left open by an early Err return
        // before closing the Root node.
        let mut depth = 0usize;
        for event in &self.events {
            match event {
                Event::Start(_) => depth += 1,
                Event::Finish => depth = depth.saturating_sub(1),
                Event::Token { .. } => {}
            }
        }
        while depth > 1 {
            self.finish();
            depth -= 1;
        }
        self.finish();
        (self.events, self.errors)
    }

    fn consume_remaining_as_error(&mut self) {
        self.start(SyntaxKind::Error);
        loop {
            match self.peek() {
                Ok(Some(_)) => {
                    self.bump();
                }
                Ok(None) => break,
                Err(err) => {
                    self.errors.push(err);
                    // `peek` keeps a token with a lexical error in `lookahead`, so consuming it
                    // here both preserves its bytes in the tree and guarantees forward progress.
                    self.bump();
                }
            }
        }
        self.finish();
    }
}
