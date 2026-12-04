//! Parser-facing token input and the lexer-backed implementation that applies dialect rules.

use crate::dialect::{Dialect, is_keyword};
use chronicle_lexer::{
    LexError, LexErrorKind, Lexer, SourceText, TextRange, Token, TokenClassification, TokenKind,
};
use chronicle_syntax::SyntaxKind;

/// Parser-facing token input, deliberately independent of Rowan.
pub trait TokenSource<'src> {
    fn current(&mut self) -> Result<Option<Token<'src>>, LexError>;
    fn bump(&mut self) -> Result<Option<Token<'src>>, LexError>;
    fn is_keyword(&self, token: Token<'src>, spelling: &str) -> bool;
    /// Reports whether a word token has the lexer's current unquoted-name
    /// shape. Keyword status and grammar-position acceptance are separate.
    fn is_identifier(&self, token: Token<'src>) -> bool;
    fn syntax_kind(&self, token: Token<'src>) -> SyntaxKind;
}

pub struct LexerSource<'src> {
    source: &'src str,
    lexer: Lexer<'src>,
    lookahead: Option<Token<'src>>,
    pending: Option<Token<'src>>,
    finished: bool,
    dialect: Dialect,
}

impl<'src> LexerSource<'src> {
    pub fn new(source: SourceText<'src>, dialect: Dialect) -> Self {
        Self {
            source: source.as_str(),
            lexer: Lexer::new(source),
            lookahead: None,
            pending: None,
            finished: false,
            dialect,
        }
    }

    /// Next token after dialect interpretation. This never fails and never drops a token: lexical
    /// errors stay on the token (`Token::error`), and the parser reports each one exactly once while
    /// keeping the token in the tree, so every source byte survives error recovery.
    fn next_token(&mut self) -> Option<Token<'src>> {
        let token = match self.pending.take() {
            Some(token) => token,
            None => self.lexer.next_token()?,
        };
        if token.kind() != TokenKind::Punctuation {
            return Some(token);
        }
        if !self.dialect.additional_punctuation.contains(&token.text) {
            return Some(unexpected_character(token));
        }
        // A dialect prefix such as `@` glues to an immediately following clean word.
        match self.lexer.next_token() {
            Some(payload)
                if payload.kind() == TokenKind::Word
                    && payload.error().is_none()
                    && payload.span.start() == token.span.end() =>
            {
                Some(Token {
                    classification: TokenClassification::Token(TokenKind::Custom),
                    text: &self.source
                        [usize::from(token.span.start())..usize::from(payload.span.end())],
                    span: TextRange::new(token.span.start(), payload.span.end()),
                })
            }
            other => {
                // Not a prefixed word: flag the prefix and keep whatever followed for the next call.
                self.pending = other;
                Some(unexpected_character(token))
            }
        }
    }
}

/// The same token, marked as an unexpected character. Text and span are unchanged.
fn unexpected_character(token: Token<'_>) -> Token<'_> {
    Token {
        classification: TokenClassification::TokenWithError {
            kind: TokenKind::Unknown,
            error: LexErrorKind::UnexpectedCharacter,
        },
        ..token
    }
}

impl<'src> TokenSource<'src> for LexerSource<'src> {
    /// `LexerSource` never returns `Err`: lexical errors travel on the token itself.
    fn current(&mut self) -> Result<Option<Token<'src>>, LexError> {
        if self.lookahead.is_none() && !self.finished {
            self.lookahead = self.next_token();
            self.finished = self.lookahead.is_none();
        }
        Ok(self.lookahead)
    }
    fn bump(&mut self) -> Result<Option<Token<'src>>, LexError> {
        let current = self.current()?;
        self.lookahead = None;
        Ok(current)
    }
    fn is_keyword(&self, token: Token<'src>, spelling: &str) -> bool {
        token.kind() == TokenKind::Word
            && token.text.eq_ignore_ascii_case(spelling)
            && is_keyword(token.text, self.dialect)
    }
    fn is_identifier(&self, token: Token<'src>) -> bool {
        token.kind() == TokenKind::Word && token.has_unquoted_name_shape()
    }
    fn syntax_kind(&self, token: Token<'src>) -> SyntaxKind {
        if token.error().is_some() {
            return SyntaxKind::Error;
        }
        match token.kind() {
            TokenKind::Word if is_keyword(token.text, self.dialect) => SyntaxKind::Keyword,
            TokenKind::Word => SyntaxKind::Identifier,
            TokenKind::QuotedIdentifier => SyntaxKind::QuotedIdentifier,
            TokenKind::Number => SyntaxKind::Number,
            TokenKind::String => SyntaxKind::String,
            TokenKind::Comma => SyntaxKind::Comma,
            TokenKind::Dot => SyntaxKind::Dot,
            TokenKind::Star => SyntaxKind::Star,
            TokenKind::LParen => SyntaxKind::LParen,
            TokenKind::RParen => SyntaxKind::RParen,
            TokenKind::Semicolon => SyntaxKind::Semicolon,
            TokenKind::Operator => SyntaxKind::Operator,
            TokenKind::Whitespace => SyntaxKind::Whitespace,
            TokenKind::LineComment => SyntaxKind::LineComment,
            TokenKind::BlockComment => SyntaxKind::BlockComment,
            TokenKind::Custom => SyntaxKind::CustomToken,
            TokenKind::Punctuation | TokenKind::Unknown => SyntaxKind::Error,
        }
    }
}
