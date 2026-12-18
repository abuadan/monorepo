//! The parser's input: every token of the source, lexed up front and interpreted for a dialect.
//!
//! The grammar only ever sees *significant* tokens. Whitespace and comments stay in `all` so the
//! tree sink can place them (see `sink.rs`), which keeps trivia placement a single policy in a
//! single place instead of a call in every production.

use chronicle_dialect::{Dialect, KeywordClass};
use chronicle_lexer::{LexErrorKind, Lexer, SourceText, TextRange, TextSize, Token, TokenKind};
use chronicle_syntax::SyntaxKind;

/// All tokens of one source text, after dialect interpretation.
///
/// Building an `Input` never fails and never drops a token: lexical errors stay on the token
/// (`Token::error`), and a token that carries one is treated as significant even if it is a
/// comment, so its bytes always reach the tree.
#[derive(Debug, Clone)]
pub struct Input<'src> {
    /// Every token in source order, including trivia.
    all: Vec<Token<'src>>,
    /// Indices into `all` of the tokens the grammar sees.
    significant: Vec<usize>,
    dialect: Dialect,
}

impl<'src> Input<'src> {
    pub fn new(source: SourceText<'src>, dialect: &Dialect) -> Self {
        let all = retokenize(source, dialect);
        let significant = all
            .iter()
            .enumerate()
            .filter(|(_, token)| !is_trivia(**token))
            .map(|(index, _)| index)
            .collect();
        Self {
            all,
            significant,
            dialect: dialect.clone(),
        }
    }

    pub fn dialect(&self) -> &Dialect {
        &self.dialect
    }

    /// The `n`th significant token.
    pub fn nth(&self, n: usize) -> Option<Token<'src>> {
        self.significant.get(n).map(|&index| self.all[index])
    }

    /// Every token, trivia included, in source order.
    pub fn tokens(&self) -> &[Token<'src>] {
        &self.all
    }

    /// Where the source ends: the position diagnostics use when input runs out.
    pub fn eof(&self) -> TextSize {
        self.all
            .last()
            .map_or_else(|| TextSize::from(0), |token| token.end())
    }

    /// Index into `tokens()` of the `n`th significant token, or `tokens().len()` past the end.
    pub(crate) fn token_index(&self, n: usize) -> usize {
        self.significant.get(n).copied().unwrap_or(self.all.len())
    }

    /// Whether `token` is the keyword `spelling` in this input's dialect.
    pub fn is_keyword(&self, token: Token<'src>, spelling: &str) -> bool {
        token.kind() == TokenKind::Word
            && token.text.eq_ignore_ascii_case(spelling)
            && self.dialect.keyword_class(token.text) == Some(KeywordClass::Reserved)
    }

    /// Whether the unquoted `word` may not be a name in this input's dialect.
    pub fn is_reserved_as_name(&self, word: &str) -> bool {
        self.dialect.is_reserved_as_name(word)
    }

    /// Whether `token` is a word the lexer found to be a name under the dialect's repertoire. The
    /// lexer checks a word's characters once (D91); this reads its verdict. Keyword status and
    /// grammar-position acceptance are separate.
    pub fn is_identifier(&self, token: Token<'src>) -> bool {
        token.kind() == TokenKind::Word && token.error().is_none()
    }

    /// The significant token directly before `token`, if it is a clean word.
    pub(crate) fn previous_word(&self, token: Token<'src>) -> Option<Token<'src>> {
        let position = self
            .significant
            .partition_point(|&index| self.all[index].end() <= token.start());
        let previous = self.nth(position.checked_sub(1)?)?;
        self.is_identifier(previous).then_some(previous)
    }

    pub fn syntax_kind(&self, token: Token<'src>) -> SyntaxKind {
        if token.error().is_some() {
            return SyntaxKind::Error;
        }
        match token.kind() {
            TokenKind::Word
                if self.dialect.keyword_class(token.text) == Some(KeywordClass::Reserved) =>
            {
                SyntaxKind::Keyword
            }
            TokenKind::Word => SyntaxKind::Identifier,
            TokenKind::QuotedIdentifier => SyntaxKind::QuotedIdentifier,
            TokenKind::Number => SyntaxKind::Number,
            TokenKind::String => SyntaxKind::String,
            TokenKind::Comma => SyntaxKind::Comma,
            TokenKind::Dot => SyntaxKind::Dot,
            TokenKind::Star => SyntaxKind::Star,
            TokenKind::LParen => SyntaxKind::LParen,
            TokenKind::RParen => SyntaxKind::RParen,
            TokenKind::LBracket => SyntaxKind::LBracket,
            TokenKind::RBracket => SyntaxKind::RBracket,
            TokenKind::Parameter => SyntaxKind::Parameter,
            TokenKind::Semicolon => SyntaxKind::Semicolon,
            TokenKind::Operator => SyntaxKind::Operator,
            TokenKind::Whitespace => SyntaxKind::Whitespace,
            TokenKind::LineComment => SyntaxKind::LineComment,
            TokenKind::BlockComment => SyntaxKind::BlockComment,
            // A glued token form has its own kind, allocated by the dialect.
            TokenKind::Custom => self
                .dialect
                .token_kind(token.text)
                .map_or(SyntaxKind::Error, SyntaxKind::from_raw),
            TokenKind::Punctuation | TokenKind::Unknown => SyntaxKind::Error,
        }
    }
}

/// Trivia the grammar never sees. A comment with a lexical error (unterminated `/*`) is not trivia:
/// the parser must report it and keep it in the tree.
fn is_trivia(token: Token<'_>) -> bool {
    token.error().is_none()
        && matches!(
            token.kind(),
            TokenKind::Whitespace | TokenKind::LineComment | TokenKind::BlockComment
        )
}

/// Lex `source` and apply the dialect's punctuation rules.
///
/// Punctuation the dialect does not declare becomes an unexpected-character token. A declared
/// prefix such as `@` glues to an immediately following clean word into one `Custom` token.
fn retokenize<'src>(source: SourceText<'src>, dialect: &Dialect) -> Vec<Token<'src>> {
    let text = source.as_str();
    let mut lexer = Lexer::new(source, dialect.lexical().clone()).peekable();
    let mut tokens = Vec::new();
    while let Some(token) = lexer.next() {
        if token.kind() != TokenKind::Punctuation {
            tokens.push(token);
        } else if !dialect.is_word_prefix(token.text) {
            tokens.push(unexpected_character(token));
        } else {
            let payload = lexer.next_if(|next| {
                next.kind() == TokenKind::Word
                    && next.error().is_none()
                    && next.span.start() == token.span.end()
            });
            tokens.push(match payload {
                Some(payload) => Token::new(
                    TokenKind::Custom,
                    None,
                    &text[usize::from(token.span.start())..usize::from(payload.span.end())],
                    TextRange::new(token.span.start(), payload.span.end()),
                ),
                None => unexpected_character(token),
            });
        }
    }
    tokens
}

/// The same token, marked as an unexpected character. Text and span are unchanged.
fn unexpected_character(token: Token<'_>) -> Token<'_> {
    token.reclassified(TokenKind::Unknown, Some(LexErrorKind::UnexpectedCharacter))
}
