//! Recursive-descent grammar for Chronicle's currently supported query statements.
//!
//! This is not yet a dispatcher for all SQL statements. `CREATE`, `ALTER`,
//! `UPDATE`, and other statement families are not parsed here.
//!
//! Entry flow: query statement -> query -> optional WITH -> query expression
//! -> query primary -> SELECT core or parenthesized query.

mod query;
mod select;

use crate::{Event, ParseError, TokenSource};
use chronicle_lexer::{LexError, Token, TokenKind};
use chronicle_syntax::SyntaxKind;

pub(super) fn parse_with_recovery<'src, I: TokenSource<'src>>(
    input: I,
) -> (Vec<Event<'src>>, Vec<ParseError>) {
    Parser::new(input).parse_recovering()
}

pub(super) struct Parser<'src, I: TokenSource<'src>> {
    input: I,
    lookahead: Option<Token<'src>>,
    events: Vec<Event<'src>>,
    errors: Vec<ParseError>,
    eof: chronicle_lexer::TextSize,
}

impl<'src, I: TokenSource<'src>> Parser<'src, I> {
    fn new(input: I) -> Self {
        Self {
            input,
            lookahead: None,
            events: Vec::new(),
            errors: Vec::new(),
            eof: chronicle_lexer::TextSize::from(0),
        }
    }

    fn parse_recovering(mut self) -> (Vec<Event<'src>>, Vec<ParseError>) {
        self.start(SyntaxKind::Root);
        if let Err(err) = self.parse_query_statement() {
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

    // Cursor and event helpers

    fn expect_keyword(&mut self, keyword: &str) -> Result<(), ParseError> {
        self.bump_trivia()?;
        if self.at_keyword(keyword)? {
            self.bump();
            Ok(())
        } else {
            Err(self.error("a required keyword"))
        }
    }

    fn expect_operator_keyword(&mut self, keyword: &str) -> Result<(), ParseError> {
        self.bump_trivia()?;
        match self.peek()? {
            Some(token) if self.input.is_keyword(token, keyword) => {
                self.bump_as(SyntaxKind::SetOperator);
                Ok(())
            }
            _ => Err(self.error("a set operator")),
        }
    }

    fn expect_name(&mut self, expected: &'static str) -> Result<(), ParseError> {
        match self.peek()? {
            Some(t) if self.is_name(t) => {
                self.bump();
                Ok(())
            }
            _ => Err(self.error(expected)),
        }
    }

    fn expect_kind(&mut self, kind: SyntaxKind, expected: &'static str) -> Result<(), ParseError> {
        if self.at_kind(kind)? {
            self.bump();
            Ok(())
        } else {
            Err(self.error(expected))
        }
    }

    fn bump_trivia(&mut self) -> Result<(), ParseError> {
        loop {
            let Some(token) = self.peek()? else {
                break;
            };
            if !is_trivia(token.kind()) {
                break;
            }
            self.bump();
        }
        Ok(())
    }

    fn at_keyword(&mut self, spelling: &str) -> Result<bool, ParseError> {
        Ok(match self.peek()? {
            Some(token) => self.input.is_keyword(token, spelling),
            None => false,
        })
    }

    fn at_kind(&mut self, kind: SyntaxKind) -> Result<bool, ParseError> {
        Ok(self
            .peek()?
            .is_some_and(|token| self.input.syntax_kind(token) == kind))
    }

    fn peek(&mut self) -> Result<Option<Token<'src>>, ParseError> {
        if self.lookahead.is_none() {
            self.lookahead = self.input.current().map_err(ParseError::lexical)?;
            if let Some(token) = self.lookahead {
                self.eof = token.end();
                // A token with a lexical error stays in `lookahead` and is reported exactly once,
                // on this first fetch. Recovery then consumes it into an `Error` node, so the
                // bytes of the malformed token are never dropped from the tree.
                if let Some(kind) = token.error() {
                    return Err(ParseError::lexical(LexError {
                        kind,
                        span: token.span,
                    }));
                }
            }
        }
        Ok(self.lookahead)
    }

    /// Consume the lookahead token, choosing its syntax kind from the token source.
    fn bump(&mut self) -> Option<Token<'src>> {
        let kind = self.input.syntax_kind(self.lookahead?);
        self.bump_as(kind)
    }

    fn bump_as(&mut self, kind: SyntaxKind) -> Option<Token<'src>> {
        let token = self.lookahead.take()?;
        // `peek` already fetched this token, so the source's own lookahead is populated and
        // `bump` cannot fail.
        let bumped = self.input.bump();
        debug_assert!(bumped.is_ok(), "lookahead was already fetched");
        self.events.push(Event::Token {
            kind,
            text: token.text,
            span: token.span,
        });
        Some(token)
    }

    pub(super) fn is_name(&self, token: Token<'src>) -> bool {
        (self.input.is_identifier(token) && !is_clause_reserved(token.text))
            || token.kind() == TokenKind::QuotedIdentifier
    }

    pub(super) fn is_name_or_literal(&self, token: Token<'src>) -> bool {
        self.is_name(token) || matches!(token.kind(), TokenKind::Number | TokenKind::String)
    }

    fn error(&mut self, expected: &'static str) -> ParseError {
        match self.lookahead {
            Some(token) => ParseError::expected(expected, token.span, Some(token.text)),
            None => {
                ParseError::expected(expected, chronicle_lexer::TextRange::empty(self.eof), None)
            }
        }
    }

    fn error_with_help(&mut self, expected: &'static str, help: &'static str) -> ParseError {
        match self.lookahead {
            Some(token) => {
                ParseError::expected_with_help(expected, token.span, Some(token.text), help)
            }
            None => ParseError::expected_with_help(
                expected,
                chronicle_lexer::TextRange::empty(self.eof),
                None,
                help,
            ),
        }
    }

    fn start(&mut self, kind: SyntaxKind) {
        self.events.push(Event::Start(kind));
    }

    fn finish(&mut self) {
        self.events.push(Event::Finish);
    }
}

fn is_trivia(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Whitespace | TokenKind::LineComment | TokenKind::BlockComment
    )
}

fn is_clause_reserved(word: &str) -> bool {
    const RESERVED: &[&str] = &[
        "ALL",
        "ALTER",
        "AS",
        "CREATE",
        "DELETE",
        "DISTINCT",
        "DROP",
        "EXCEPT",
        "FROM",
        "GROUP",
        "HAVING",
        "INSERT",
        "INTERSECT",
        "INTO",
        "JOIN",
        "LIMIT",
        "ON",
        "ORDER",
        "QUALIFY",
        "RECURSIVE",
        "SELECT",
        "SET",
        "UNION",
        "UPDATE",
        "USING",
        "VALUES",
        "WHERE",
        "WITH",
    ];
    RESERVED.iter().any(|kw| word.eq_ignore_ascii_case(kw))
}
