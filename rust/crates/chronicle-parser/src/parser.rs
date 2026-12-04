//! The parser: token cursor, event emission, expectations and error construction.
//!
//! Grammar productions live in `grammar/` and use only the `pub(crate)` methods here.

use crate::{Event, ParseError, TokenSource};
use chronicle_lexer::{LexError, Token, TokenKind};
use chronicle_syntax::SyntaxKind;

pub(crate) struct Parser<'src, I: TokenSource<'src>> {
    input: I,
    lookahead: Option<Token<'src>>,
    pub(crate) events: Vec<Event<'src>>,
    pub(crate) errors: Vec<ParseError>,
    eof: chronicle_lexer::TextSize,
}

impl<'src, I: TokenSource<'src>> Parser<'src, I> {
    pub(crate) fn new(input: I) -> Self {
        Self {
            input,
            lookahead: None,
            events: Vec::new(),
            errors: Vec::new(),
            eof: chronicle_lexer::TextSize::from(0),
        }
    }

    // Cursor and event helpers

    pub(crate) fn expect_keyword(&mut self, keyword: &str) -> Result<(), ParseError> {
        self.bump_trivia()?;
        if self.at_keyword(keyword)? {
            self.bump();
            Ok(())
        } else {
            Err(self.error("a required keyword"))
        }
    }

    pub(crate) fn expect_operator_keyword(&mut self, keyword: &str) -> Result<(), ParseError> {
        self.bump_trivia()?;
        match self.peek()? {
            Some(token) if self.input.is_keyword(token, keyword) => {
                self.bump_as(SyntaxKind::SetOperator);
                Ok(())
            }
            _ => Err(self.error("a set operator")),
        }
    }

    pub(crate) fn expect_name(&mut self, expected: &'static str) -> Result<(), ParseError> {
        match self.peek()? {
            Some(t) if self.is_name(t) => {
                self.bump();
                Ok(())
            }
            _ => Err(self.error(expected)),
        }
    }

    pub(crate) fn expect_kind(
        &mut self,
        kind: SyntaxKind,
        expected: &'static str,
    ) -> Result<(), ParseError> {
        if self.at_kind(kind)? {
            self.bump();
            Ok(())
        } else {
            Err(self.error(expected))
        }
    }

    pub(crate) fn bump_trivia(&mut self) -> Result<(), ParseError> {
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

    pub(crate) fn at_keyword(&mut self, spelling: &str) -> Result<bool, ParseError> {
        Ok(match self.peek()? {
            Some(token) => self.input.is_keyword(token, spelling),
            None => false,
        })
    }

    pub(crate) fn at_kind(&mut self, kind: SyntaxKind) -> Result<bool, ParseError> {
        Ok(self
            .peek()?
            .is_some_and(|token| self.input.syntax_kind(token) == kind))
    }

    pub(crate) fn peek(&mut self) -> Result<Option<Token<'src>>, ParseError> {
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
    pub(crate) fn bump(&mut self) -> Option<Token<'src>> {
        let kind = self.input.syntax_kind(self.lookahead?);
        self.bump_as(kind)
    }

    pub(crate) fn bump_as(&mut self, kind: SyntaxKind) -> Option<Token<'src>> {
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

    pub(crate) fn is_name(&self, token: Token<'src>) -> bool {
        (self.input.is_identifier(token) && !is_clause_reserved(token.text))
            || token.kind() == TokenKind::QuotedIdentifier
    }

    pub(crate) fn is_name_or_literal(&self, token: Token<'src>) -> bool {
        self.is_name(token) || matches!(token.kind(), TokenKind::Number | TokenKind::String)
    }

    pub(crate) fn error(&mut self, expected: &'static str) -> ParseError {
        match self.lookahead {
            Some(token) => ParseError::expected(expected, token.span, Some(token.text)),
            None => {
                ParseError::expected(expected, chronicle_lexer::TextRange::empty(self.eof), None)
            }
        }
    }

    pub(crate) fn error_with_help(
        &mut self,
        expected: &'static str,
        help: &'static str,
    ) -> ParseError {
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

    pub(crate) fn start(&mut self, kind: SyntaxKind) {
        self.events.push(Event::Start(kind));
    }

    pub(crate) fn finish(&mut self) {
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
