//! The parser's input: every token of the source, lexed up front and interpreted for a dialect.
//!
//! The grammar only ever sees *significant* tokens. Whitespace and comments stay in `all` so the
//! tree sink can place them (see `sink.rs`), which keeps trivia placement a single policy in a
//! single place instead of a call in every production.

use crate::Syntax;
use crate::spec::{NamePosition, Separator};
use chronicle_language::KeywordClass;
use chronicle_lexer::{LexErrorKind, Lexer, SourceText, TextRange, TextSize, Token, TokenKind};
use chronicle_syntax::SyntaxKind;
use std::sync::OnceLock;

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
    /// Which significant tokens are batch separators, in order (`Separator::BatchLine`).
    batch_lines: Vec<usize>,
    /// Where each `(` that nothing closes starts, in order. Computed at the first
    /// [`is_never_closed`](Self::is_never_closed), since only a failed parse asks.
    never_closed: OnceLock<Vec<TextSize>>,
    syntax: Syntax,
}

impl<'src> Input<'src> {
    pub fn new(source: SourceText<'src>, syntax: &Syntax) -> Self {
        let all = lex(source, syntax);
        let significant: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, token)| !is_trivia(**token))
            .map(|(index, _)| index)
            .collect();
        let batch_lines = batch_lines(&all, &significant, syntax);
        Self {
            all,
            significant,
            batch_lines,
            never_closed: OnceLock::new(),
            syntax: syntax.clone(),
        }
    }

    pub fn syntax(&self) -> &Syntax {
        &self.syntax
    }

    /// The `n`th significant token.
    pub fn nth(&self, n: usize) -> Option<Token<'src>> {
        self.significant.get(n).map(|&index| self.all[index])
    }

    /// The first batch separator at or after the `n`th significant token, as its own number.
    pub(crate) fn next_batch_line(&self, n: usize) -> Option<usize> {
        let index = self.batch_lines.partition_point(|&line| line < n);
        self.batch_lines.get(index).copied()
    }

    /// Whether the text shows that nothing closes the `(` at `open`: no `)` pairs with it before
    /// the statement ends. An unterminated quote or comment takes in the rest of the text, so the
    /// brackets open there are not known to lack a closer.
    pub(crate) fn is_never_closed(&self, open: TextRange) -> bool {
        self.never_closed
            .get_or_init(|| self.find_never_closed())
            .binary_search(&open.start())
            .is_ok()
    }

    fn find_never_closed(&self) -> Vec<TextSize> {
        let mut never_closed = Vec::new();
        let mut open = Vec::new();
        for (n, &index) in self.significant.iter().enumerate() {
            let token = self.all[index];
            match token.kind() {
                TokenKind::LParen => open.push(token.start()),
                TokenKind::RParen => {
                    open.pop();
                }
                _ if is_unterminated(token) => open.clear(),
                _ if self.ends_statement(n, token) => never_closed.append(&mut open),
                _ => {}
            }
        }
        never_closed.append(&mut open);
        never_closed
    }

    /// Whether `token`, the `n`th significant one, is one of the dialect's statement separators.
    pub(crate) fn ends_statement(&self, n: usize, token: Token<'src>) -> bool {
        self.batch_lines.binary_search(&n).is_ok()
            || self.syntax.separators().iter().any(|separator| {
                matches!(separator, Separator::Terminator(symbol) if token.text() == symbol.text())
            })
    }

    /// Every token, trivia included, in source order.
    pub fn tokens(&self) -> &[Token<'src>] {
        &self.all
    }

    /// Index into `tokens()` of the `n`th significant token, or `tokens().len()` past the end.
    pub(crate) fn token_index(&self, n: usize) -> usize {
        self.significant.get(n).copied().unwrap_or(self.all.len())
    }

    /// Whether `token` is the keyword `spelling` in this input's dialect.
    pub fn is_keyword(&self, token: Token<'src>, spelling: &str) -> bool {
        token.kind() == TokenKind::Word
            && token.text().eq_ignore_ascii_case(spelling)
            && self.syntax.words().keyword_class(token.text()) == Some(KeywordClass::Reserved)
    }

    /// Whether the unquoted `word` may be a name at `position` in this input's dialect.
    pub fn may_be_name(&self, word: &str, position: NamePosition) -> bool {
        self.syntax.words().may_be_name(word, position)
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

    /// The tree kind `token` has wherever it is consumed, or [`TreeKind::Word`] for a clean
    /// word, whose kind (keyword or name) only the grammar decides where it consumes it (D91).
    /// The input reports facts about a word ([`Input::is_keyword`],
    /// [`Input::may_be_name`]) but never guesses its kind.
    pub fn tree_kind(&self, token: Token<'src>) -> TreeKind {
        if token.error().is_some() {
            return TreeKind::Fixed(SyntaxKind::Error);
        }
        TreeKind::Fixed(match token.kind() {
            TokenKind::Word => return TreeKind::Word,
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
            // What a prefixed word means, and its node, is the grammar's, where it parses it.
            TokenKind::PrefixedWord => SyntaxKind::PrefixedWord,
            TokenKind::Unknown => SyntaxKind::Error,
        })
    }
}

/// The tree kind a token has before any grammar position consumes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeKind {
    /// The kind the token has wherever it is consumed: punctuation, a literal, trivia, a quoted
    /// name, or `Error` for a token with a lexical error.
    Fixed(SyntaxKind),
    /// A clean word. The grammar consumes it as a `Keyword` or as a name (`Identifier`); nothing
    /// before that decides which (D91).
    Word,
}

/// The significant tokens that are a batch word of the dialect alone on its line: a line break, or
/// an end of the source, lies between the word and the tokens on each side.
fn batch_lines(all: &[Token<'_>], significant: &[usize], syntax: &Syntax) -> Vec<usize> {
    let words: Vec<&str> = syntax
        .separators()
        .iter()
        .filter_map(|separator| match separator {
            Separator::BatchLine(word) => Some(word.text()),
            Separator::Terminator(_) => None,
        })
        .collect();
    if words.is_empty() {
        return Vec::new();
    }
    let breaks = |trivia: &[Token<'_>]| {
        trivia
            .iter()
            .any(|token| token.text().contains(['\n', '\r']))
    };
    let alone = |n: usize, index: usize| {
        let before = n
            .checked_sub(1)
            .and_then(|previous| significant.get(previous))
            .is_none_or(|&previous| breaks(&all[previous + 1..index]));
        let after = significant
            .get(n + 1)
            .is_none_or(|&next| breaks(&all[index + 1..next]));
        before && after
    };
    significant
        .iter()
        .enumerate()
        .filter(|&(n, &index)| {
            let token = all[index];
            token.error().is_none()
                && token.kind() == TokenKind::Word
                && words
                    .iter()
                    .any(|word| token.text().eq_ignore_ascii_case(word))
                && alone(n, index)
        })
        .map(|(n, _)| n)
        .collect()
}

/// Whether `token` has no end of its own, so it runs to the end of the text.
fn is_unterminated(token: Token<'_>) -> bool {
    match token.error() {
        Some(
            LexErrorKind::UnterminatedString
            | LexErrorKind::UnterminatedQuotedIdentifier
            | LexErrorKind::UnterminatedDollarString
            | LexErrorKind::UnterminatedBlockComment,
        ) => true,
        Some(
            LexErrorKind::UnexpectedCharacter
            | LexErrorKind::InvalidName
            | LexErrorKind::MalformedNumber,
        )
        | None => false,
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

/// Every token of `source`, as the lexer classified it under the dialect's lexing. Nothing is
/// glued or reclassified here: the lexer runs the dialect's token shapes (D91).
fn lex<'src>(source: SourceText<'src>, syntax: &Syntax) -> Vec<Token<'src>> {
    Lexer::new(source, syntax.checked_lexical()).collect()
}
