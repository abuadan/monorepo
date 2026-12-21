//! The parser: token cursor, event emission, expectations and error construction.
//!
//! Grammar productions live in `grammar/` and use only the `pub(crate)` methods here. The cursor
//! sees significant tokens only; trivia is placed by the tree sink (see `sink.rs`).

use crate::error::Delimiter;
use crate::keywords::{Keyword, KeywordClass};
use crate::{Event, Expectation, Input, NamePosition, ParseError};
use chronicle_lexer::{LexError, NumberShape, Shape, TextRange, Token, TokenKind};
use chronicle_syntax::SyntaxKind;

pub(crate) struct Parser<'a> {
    input: &'a Input<'a>,
    pos: usize,
    events: Vec<Event>,
    errors: Vec<ParseError>,
    /// Nodes started and not yet finished.
    open: usize,
    /// How many [`nested`](Self::nested) constructs are being parsed.
    depth: usize,
    /// How many parenthesised constructs ([`delimited`](Self::delimited)) enclose the cursor, so
    /// recovery knows whether a `)` closes something or is just junk.
    parens: usize,
}

/// Where a failed construct resumes, which decides how recovery skips.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Recover {
    /// An item of a list: stop at the separator or whatever ends the list, and do not skip a token
    /// that is already a stop (the caller consumes the separator itself).
    Item,
    /// A clause: stop at the next clause, and always skip at least the token that failed.
    Clause,
    /// A statement: stop only at a `;`, without tracking parentheses, and always skip at least the
    /// token that failed.
    Statement,
}

/// The deepest nesting the parser follows: parentheses, subqueries and chained prefix or
/// right-associative operators each count. Recursive descent uses the thread's stack, so input
/// nested without limit would overflow it and abort the process. Real queries stay far below this.
pub(crate) const MAX_DEPTH: usize = 256;

impl<'a> Parser<'a> {
    pub(crate) fn new(input: &'a Input<'a>) -> Self {
        Self {
            input,
            pos: 0,
            events: Vec::new(),
            errors: Vec::new(),
            open: 0,
            depth: 0,
            parens: 0,
        }
    }

    /// Run `inner` one level deeper, or fail with `NestingTooDeep` past [`MAX_DEPTH`]. Every
    /// recursive production goes through this, so no input can exhaust the stack.
    pub(crate) fn nested<T>(
        &mut self,
        inner: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        if self.depth >= MAX_DEPTH {
            let span = match self.peek() {
                Some(token) => token.span,
                None => TextRange::empty(self.input.eof()),
            };
            return Err(ParseError::nesting_too_deep(MAX_DEPTH, span));
        }
        self.depth += 1;
        let result = inner(self);
        self.depth -= 1;
        result
    }

    /// Record an error without stopping.
    pub(crate) fn report(&mut self, error: ParseError) {
        self.errors.push(error);
    }

    /// How many significant tokens have been consumed, to tell whether a construct made progress.
    pub(crate) fn position(&self) -> usize {
        self.pos
    }

    /// How many nodes are started and not yet finished.
    pub(crate) fn open_nodes(&self) -> usize {
        self.open
    }

    /// This parser, leaving a fresh one over the same input in its place: how a hook is lent the
    /// parser (`ParserApi`). Put it back with `*parser = lent` when the hook returns.
    pub(crate) fn lend(&mut self) -> Self {
        let fresh = Self::new(self.input);
        std::mem::replace(self, fresh)
    }

    /// The events and errors, consuming the parser.
    pub(crate) fn into_parts(self) -> (Vec<Event>, Vec<ParseError>) {
        (self.events, self.errors)
    }

    // Cursor and event helpers

    pub(crate) fn expect_keyword(&mut self, keyword: Keyword) -> Result<(), ParseError> {
        if self.at_keyword(keyword) {
            self.bump();
            Ok(())
        } else {
            Err(self.error(Expectation::Keyword(keyword)))
        }
    }

    /// The error for a name that was needed and is not here. A clean reserved word where a name
    /// was needed gets its own error and a quoting hint.
    pub(crate) fn name_error(&self, position: NamePosition) -> ParseError {
        match self.peek() {
            Some(token)
                if token.error().is_none()
                    && self.input.is_identifier(token)
                    && self.input.is_reserved_as_name(token.text) =>
            {
                ParseError::reserved_word_as_name(
                    token,
                    self.syntax().lexical().identifier_quotes.first().copied(),
                )
            }
            _ => self.error(Expectation::Name(position)),
        }
    }

    pub(crate) fn expect_kind(
        &mut self,
        kind: SyntaxKind,
        expected: Expectation,
    ) -> Result<(), ParseError> {
        if self.at_kind(kind) {
            self.bump();
            Ok(())
        } else {
            Err(self.error(expected))
        }
    }

    /// Parse `open inner close` for a paired delimiter.
    ///
    /// If input ends before the closer the error is `UnclosedDelimiter`; if another token is found it
    /// is an unexpected-token error. Both point back at the opener as a related span.
    pub(crate) fn delimited(
        &mut self,
        delimiter: Delimiter,
        inner: impl FnOnce(&mut Self) -> Result<(), ParseError>,
    ) -> Result<(), ParseError> {
        let (open_kind, close_kind) = match delimiter {
            Delimiter::Parenthesis => (SyntaxKind::LParen, SyntaxKind::RParen),
        };
        let Some(open) = self.peek().map(|token| token.span) else {
            return Err(self.error(Expectation::Symbol(delimiter.open())));
        };
        self.expect_kind(open_kind, Expectation::Symbol(delimiter.open()))?;
        self.parens += 1;
        let result = self.nested(inner);
        self.parens -= 1;
        if let Err(inner_error) = result {
            // The contents failed. If recovery will not stop at the closer, also report the closer
            // that is missing, so one mistake does not hide the other.
            if self.at_kind(close_kind) {
                return Err(inner_error);
            }
            self.report(inner_error);
            return Err(self.closer_error(delimiter, open));
        }
        if self.at_kind(close_kind) {
            self.bump();
            return Ok(());
        }
        Err(self.closer_error(delimiter, open))
    }

    fn closer_error(&self, delimiter: Delimiter, open: TextRange) -> ParseError {
        match self.peek() {
            None => ParseError::unclosed_delimiter(delimiter, open, self.last_consumed()),
            Some(_) => self
                .error(Expectation::Symbol(delimiter.close()))
                .with_open_delimiter(open, delimiter),
        }
    }

    pub(crate) fn at_keyword(&self, keyword: Keyword) -> bool {
        self.nth_is_keyword(0, keyword)
    }

    /// Whether the next token is a word (a keyword or an unquoted name).
    pub(crate) fn at_word(&self) -> bool {
        self.peek()
            .is_some_and(|token| token.kind() == TokenKind::Word)
    }

    pub(crate) fn at_kind(&self, kind: SyntaxKind) -> bool {
        self.peek()
            .is_some_and(|token| self.input.syntax_kind(token) == kind)
    }

    /// The significant token `n` places after the next one (0 is the next), without consuming it.
    pub(crate) fn nth(&self, n: usize) -> Option<Token<'a>> {
        self.input.nth(self.pos + n)
    }

    /// The syntax being parsed with. It outlives the parser's own borrow, so it can be held while the
    /// parser is advanced.
    pub(crate) fn syntax(&self) -> &'a crate::Syntax {
        self.input.syntax()
    }

    /// The next significant token, without consuming it.
    pub(crate) fn peek(&self) -> Option<Token<'a>> {
        self.input.nth(self.pos)
    }

    /// Consume the next token, choosing its syntax kind from the input.
    pub(crate) fn bump(&mut self) {
        if let Some(token) = self.peek() {
            self.bump_as(self.input.syntax_kind(token));
        }
    }

    /// Consume a name token. A name is always an `Identifier` or `QuotedIdentifier` in the tree, even
    /// when its spelling is on the ANSI reserved word list, so semantic code can find names by kind.
    pub(crate) fn bump_name(&mut self) {
        match self.peek() {
            Some(token) if token.kind() == TokenKind::QuotedIdentifier => {
                self.bump_as(SyntaxKind::QuotedIdentifier);
            }
            Some(_) => self.bump_as(SyntaxKind::Identifier),
            None => {}
        }
    }

    pub(crate) fn bump_as(&mut self, kind: SyntaxKind) {
        if self.peek().is_some() {
            self.events.push(Event::Token { kind });
            self.pos += 1;
        }
    }

    /// Whether `token` can stand as a name. A token carrying a lexical error never can.
    pub(crate) fn is_name(&self, token: Token<'a>) -> bool {
        token.error().is_none()
            && ((self.input.is_identifier(token) && !self.input.is_reserved_as_name(token.text))
                || token.kind() == TokenKind::QuotedIdentifier)
    }

    /// Whether `token` can be an alias written without `AS`. That is stricter than a name: a word
    /// the dialect reserves (`LEFT`, `WINDOW`, `UNION`) is more likely the next clause than an alias.
    pub(crate) fn is_bare_alias(&self, token: Token<'a>) -> bool {
        self.is_name(token)
            && (token.kind() == TokenKind::QuotedIdentifier
                || self.input.syntax().words().keyword_class(token.text)
                    != Some(KeywordClass::Reserved))
    }

    pub(crate) fn is_name_or_literal(&self, token: Token<'a>) -> bool {
        self.is_name(token) || is_literal(token)
    }

    /// An "expected X" error at the next token, or at the end of input.
    ///
    /// When the next token carries a lexical error, that error is the real problem and is
    /// reported instead, with the token's full extent.
    pub(crate) fn error(&self, expected: Expectation) -> ParseError {
        match self.peek() {
            Some(token) => lexical_error(token)
                .unwrap_or_else(|| ParseError::unexpected_token(token, expected, self.input)),
            None => ParseError::unexpected_eof(self.last_consumed(), expected),
        }
    }

    pub(crate) fn error_with_help(&self, expected: Expectation, help: &'static str) -> ParseError {
        self.error(expected).with_help(help)
    }

    /// The last significant token consumed, which is where missing syntax is reported.
    fn last_consumed(&self) -> Option<Token<'a>> {
        self.pos
            .checked_sub(1)
            .and_then(|index| self.input.nth(index))
    }

    pub(crate) fn start(&mut self, kind: SyntaxKind) {
        self.events.push(Event::Start(kind));
        self.open += 1;
    }

    /// A position in the event stream, to start a node at later with [`start_at`](Self::start_at).
    pub(crate) fn checkpoint(&self) -> usize {
        self.events.len()
    }

    /// The kind of the node that begins at `checkpoint`, or `None` if a token does (a bare literal).
    pub(crate) fn node_kind_at(&self, checkpoint: usize) -> Option<SyntaxKind> {
        match self.events.get(checkpoint) {
            Some(Event::Start(kind)) => Some(*kind),
            _ => None,
        }
    }

    /// Start a node of `kind` at an earlier `checkpoint` and finish it here, so it wraps everything
    /// emitted since.
    ///
    /// This is how an operator's left operand, already parsed, ends up inside the operator's node.
    /// The insertion shifts only the events since the checkpoint, which are that operand's own, and
    /// no other checkpoint is held across it.
    pub(crate) fn start_at(&mut self, checkpoint: usize, kind: SyntaxKind) {
        self.events.insert(checkpoint, Event::Start(kind));
        self.events.push(Event::Finish);
    }

    /// Whether the significant token `n` places ahead is the keyword `spelling`.
    pub(crate) fn nth_is_keyword(&self, n: usize, keyword: Keyword) -> bool {
        self.nth(n)
            .is_some_and(|token| self.input.is_keyword(token, keyword.as_str()))
    }

    /// Whether the significant token `n` places ahead is the word `spelling`, whatever its keyword
    /// class. For words a grammar uses in one place but a dialect need not reserve.
    pub(crate) fn nth_is_word(&self, n: usize, spelling: &str) -> bool {
        self.nth(n).is_some_and(|token| {
            token.error().is_none()
                && token.kind() == TokenKind::Word
                && token.text.eq_ignore_ascii_case(spelling)
        })
    }

    /// Run `inner`; if it fails, record the error, close the nodes it left open, and skip to the
    /// next place parsing can safely continue (see [`Recover`] and `recover_to`). The parse goes on
    /// instead of ending at the first error, so one mistake does not hide the rest of the file.
    ///
    /// `stop` says where a skip ends. Termination: `inner` either consumes a token or fails;
    /// `recover_to` consumes at least one token when `inner` consumed none and `mode` forces
    /// progress, so a caller that loops over `guard` always advances.
    pub(crate) fn guard(
        &mut self,
        mode: Recover,
        stop: impl Fn(&Self) -> bool,
        inner: impl FnOnce(&mut Self) -> Result<(), ParseError>,
    ) {
        let depth = self.open;
        let before = self.pos;
        if let Err(error) = inner(self) {
            self.report(error);
            while self.open > depth {
                self.finish();
            }
            self.recover_to(mode, stop, self.pos == before);
        }
    }

    /// Skip tokens into one `Error` node up to a token `stop` accepts. A nested `(` ... `)` is
    /// skipped whole when `mode` tracks parentheses, and an unmatched `)` always ends the skip,
    /// since it closes something the caller is inside. `no_progress` forces the first token to be
    /// skipped even if it is a stop token, for modes that must advance.
    fn recover_to(&mut self, mode: Recover, stop: impl Fn(&Self) -> bool, no_progress: bool) {
        let track_parens = mode != Recover::Statement;
        let force_first = no_progress && mode != Recover::Item;
        let mut parens = 0_usize;
        let mut skipped = false;
        while let Some(token) = self.peek() {
            let forced = force_first && !skipped;
            let closes_enclosing =
                track_parens && self.parens > 0 && token.kind() == TokenKind::RParen;
            if !forced && parens == 0 && (stop(self) || closes_enclosing) {
                break;
            }
            if !skipped {
                self.start(SyntaxKind::Error);
                skipped = true;
            }
            // A skipped token with a lexical error is still reported, once.
            if let Some(error) = lexical_error(token)
                && self.errors.last().map(ParseError::span) != Some(error.span())
            {
                self.report(error);
            }
            if track_parens {
                match token.kind() {
                    TokenKind::LParen => parens += 1,
                    TokenKind::RParen => parens = parens.saturating_sub(1),
                    _ => {}
                }
            }
            self.bump();
        }
        if skipped {
            self.finish();
        }
    }

    pub(crate) fn finish(&mut self) {
        self.events.push(Event::Finish);
        self.open = self.open.saturating_sub(1);
    }
}

/// Whether `token` is a clean literal in a value position: a decimal or radix number, a string or
/// a parameter. A large-object length (`10K`) is a number token, and no value.
///
/// The shape is read by one exhaustive `match`, so a new shape is a compile error here until it is
/// decided (M20-24). Grammar positions ask this function; none compares `TokenKind::Number` or
/// `TokenKind::String` to decide whether a token is accepted.
pub(crate) fn is_literal(token: Token<'_>) -> bool {
    token.error().is_none() && is_value_shape(token.shape())
}

fn is_value_shape(shape: Shape) -> bool {
    match shape {
        Shape::Number(NumberShape::Decimal | NumberShape::Radix(_))
        | Shape::String(_)
        | Shape::Parameter(_) => true,
        Shape::Number(NumberShape::Length(_))
        | Shape::Plain
        | Shape::QuotedIdentifier(_)
        | Shape::PrefixedWord(_) => false,
    }
}

/// Whether `token` is a clean large-object length (`10K`), which a size argument takes and a value
/// position does not.
pub(crate) fn is_length(token: Token<'_>) -> bool {
    token.error().is_none()
        && match token.shape() {
            Shape::Number(NumberShape::Length(_)) => true,
            Shape::Number(NumberShape::Decimal | NumberShape::Radix(_))
            | Shape::Plain
            | Shape::String(_)
            | Shape::QuotedIdentifier(_)
            | Shape::Parameter(_)
            | Shape::PrefixedWord(_) => false,
        }
}

/// Whether `token` is a clean string of any prefix or quoting, such as the operand of `UESCAPE`.
pub(crate) fn is_string(token: Token<'_>) -> bool {
    token.error().is_none()
        && match token.shape() {
            Shape::String(_) => true,
            Shape::Number(_)
            | Shape::Plain
            | Shape::QuotedIdentifier(_)
            | Shape::Parameter(_)
            | Shape::PrefixedWord(_) => false,
        }
}

/// Whether `token` is a clean number a hook may read as one: a decimal or radix number, not a
/// length.
pub(crate) fn is_number(token: Token<'_>) -> bool {
    token.error().is_none()
        && match token.shape() {
            Shape::Number(NumberShape::Decimal | NumberShape::Radix(_)) => true,
            Shape::Number(NumberShape::Length(_))
            | Shape::Plain
            | Shape::String(_)
            | Shape::QuotedIdentifier(_)
            | Shape::Parameter(_)
            | Shape::PrefixedWord(_) => false,
        }
}

/// Whether `token` is a literal (of any shape, a length included) or a quoted name, whose text is
/// data and never a keyword, an operator or punctuation.
pub(crate) fn is_quoted_or_literal(token: Token<'_>) -> bool {
    match token.shape() {
        Shape::Number(_) | Shape::String(_) | Shape::Parameter(_) | Shape::QuotedIdentifier(_) => {
            true
        }
        Shape::Plain | Shape::PrefixedWord(_) => false,
    }
}

/// The lexical error carried by `token`, if any, as a parse error spanning the whole token.
pub(crate) fn lexical_error(token: Token<'_>) -> Option<ParseError> {
    token.error().map(|kind| {
        ParseError::from(LexError {
            kind,
            span: token.span,
        })
    })
}
