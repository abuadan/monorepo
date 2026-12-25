//! The parser: token cursor, event emission, expectations and error construction.
//!
//! Grammar productions live in `grammar/` and use only the `pub(crate)` methods here. The cursor
//! sees significant tokens only; trivia is placed by the tree sink (see `sink.rs`).

mod unsupported;
#[cfg(test)]
pub(crate) use unsupported::EVENTS_READ;

use crate::KeywordClass;
use crate::error::Delimiter;
use crate::input::TreeKind;
use crate::{Event, Expectation, Input, NamePosition, ParseError};
use chronicle_lexer::{LexError, NumberShape, Shape, TextRange, TextSize, Token, TokenKind};
use chronicle_syntax::{SyntaxKind, with_room};
use std::ops::Range;
use unsupported::{Began, ReadBack};

pub(crate) struct Parser<'a> {
    input: &'a Input<'a>,
    pos: usize,
    /// The batch separator that ends the batch being parsed, if one follows: no construct sees it
    /// or anything after it (`Separator::BatchLine`). While the statement is
    /// [given up](Self::given_up) it is the position itself, which hides the rest.
    batch_line: Option<usize>,
    events: Vec<Event>,
    errors: Vec<ParseError>,
    /// Nodes started and not yet finished.
    open: usize,
    /// How many [`nested`](Self::nested) constructs are being parsed.
    depth: usize,
    /// How many parenthesised constructs ([`delimited`](Self::delimited)) enclose the cursor, so
    /// recovery knows whether a `)` closes something or is just junk.
    parens: usize,
    /// The brackets open at the cursor.
    brackets: OpenBrackets,
    began: Began,
    /// Whether the statement goes on with something the dialect does not read yet, so nothing more
    /// of it is parsed or reported (D93).
    given_up: bool,
    /// The events that closed the nodes of the production that failed last. They are the last
    /// events only until something else is parsed.
    failed: Range<usize>,
    /// What was read back from the events, once an error needed it.
    read_back: Option<Box<ReadBack>>,
}

/// The brackets consumed and not closed yet, outermost first: what recovery needs to tell a comma
/// inside a failed item from the comma after it. Kept as tokens are consumed, so that each of
/// thousands of nested constructs that fail together finds its own without reading them again.
#[derive(Debug, Default)]
struct OpenBrackets(Vec<OpenBracket>);

#[derive(Debug, Clone, Copy)]
struct OpenBracket {
    bracket: Bracket,
    /// The position of its token.
    position: usize,
    /// The position of the innermost `(` open here, this one included.
    paren: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bracket {
    Round,
    Square,
}

impl OpenBrackets {
    /// Take in the token at `position`. A `)` also closes every `[` opened since its `(`, so a `[`
    /// that is never closed ends with the brackets around it; a `]` closes only a `[` directly
    /// inside.
    fn see(&mut self, token: TokenKind, position: usize) {
        match token {
            TokenKind::LParen => self.0.push(OpenBracket {
                bracket: Bracket::Round,
                position,
                paren: Some(position),
            }),
            TokenKind::LBracket => self.0.push(OpenBracket {
                bracket: Bracket::Square,
                position,
                paren: self.0.last().and_then(|around| around.paren),
            }),
            TokenKind::RParen => while self.pop() == Some(Bracket::Square) {},
            TokenKind::RBracket
                if self.0.last().map(|open| open.bracket) == Some(Bracket::Square) =>
            {
                self.pop();
            }
            _ => {}
        }
    }

    fn pop(&mut self) -> Option<Bracket> {
        self.0.pop().map(|open| open.bracket)
    }

    /// Whether a bracket opened at `position` or after it is still open.
    fn any_since(&self, position: usize) -> bool {
        self.0.last().is_some_and(|open| open.position >= position)
    }

    /// Whether a `(` opened at `position` or after it is still open.
    fn paren_since(&self, position: usize) -> bool {
        self.0
            .last()
            .and_then(|open| open.paren)
            .is_some_and(|paren| paren >= position)
    }
}

/// The opener of a pair that [`Parser::open_delimiter`] consumed, to be given back to
/// [`Parser::close_delimiter`].
#[must_use = "close it with `close_delimiter`"]
pub(crate) struct OpenDelimiter {
    delimiter: Delimiter,
    at: TextRange,
}

/// Where a construct began, in open nodes and tokens consumed.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Mark {
    open: usize,
    position: usize,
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

/// The deepest nesting the parser follows, counted in its own steps: a parenthesis takes two, a
/// prefix operator one, `a IN (SELECT .. WHERE ..)` five. The constructs measured all nest at least
/// 1,000 levels deep.
///
/// It says nothing about SQL. The stack grows with the nesting (`chronicle_syntax::with_room`), and
/// what bounds it is what cannot grow: rowan frees a tree by recursion when a `SyntaxNode` outlives
/// its [`Parse`](crate::Parse).
pub const MAX_DEPTH: usize = 5_120;

impl<'a> Parser<'a> {
    pub(crate) fn new(input: &'a Input<'a>) -> Self {
        Self {
            input,
            pos: 0,
            batch_line: input.next_batch_line(0),
            events: Vec::new(),
            errors: Vec::new(),
            open: 0,
            depth: 0,
            parens: 0,
            brackets: OpenBrackets::default(),
            began: Began::default(),
            given_up: false,
            failed: 0..0,
            read_back: None,
        }
    }

    /// Run `inner` one level deeper, or fail with `NestingTooDeep` past [`MAX_DEPTH`]. Every
    /// recursive production goes through this, so no input can exhaust the stack.
    pub(crate) fn nested<T>(
        &mut self,
        inner: impl FnOnce(&mut Self) -> Result<T, ParseError>,
    ) -> Result<T, ParseError> {
        self.enter_nesting()?;
        let result = with_room(|| inner(self));
        self.leave_nesting();
        result
    }

    /// Go one level deeper, or fail with `NestingTooDeep` at the next token past [`MAX_DEPTH`].
    /// The one place nesting is counted: [`nested`](Self::nested) for the core grammar and
    /// `ParserApi::wrap` for hooks both come here, so both fail with the same error. Pair each
    /// success with [`leave_nesting`](Self::leave_nesting).
    pub(crate) fn enter_nesting(&mut self) -> Result<(), ParseError> {
        if self.depth >= MAX_DEPTH {
            return Err(ParseError::nesting_too_deep(MAX_DEPTH, self.next_span()));
        }
        self.depth += 1;
        Ok(())
    }

    /// Come back up the level [`enter_nesting`](Self::enter_nesting) went down.
    pub(crate) fn leave_nesting(&mut self) {
        self.leave_nesting_by(1);
    }

    /// Come back up `levels` levels that [`enter_nesting`](Self::enter_nesting) went down. Every
    /// caller gives back only levels it entered, so more would be our own bug (R4).
    pub(crate) fn leave_nesting_by(&mut self, levels: usize) {
        debug_assert!(
            levels <= self.depth,
            "left {levels} nesting levels at depth {}",
            self.depth
        );
        self.depth -= levels;
    }

    /// Where an error about the next token points: the token, or zero-width after the last
    /// significant token when input has ended (R8).
    pub(crate) fn next_span(&self) -> TextRange {
        match self.peek() {
            Some(token) => token.span(),
            None => TextRange::empty(
                self.last_consumed()
                    .map_or_else(|| TextSize::from(0), |token| token.end()),
            ),
        }
    }

    /// Record an error without stopping. This is the one place that asks whether a construct the
    /// dialect does not read yet caused it (D93), so an error nobody reports changes nothing; if one
    /// did, the statement is given up.
    pub(crate) fn report(&mut self, error: ParseError) {
        if self.given_up {
            return;
        }
        match self.unsupported_for(&error) {
            Some(unsupported) => {
                self.errors.push(unsupported);
                self.give_up_statement();
            }
            None => self.errors.push(error),
        }
    }

    /// How many significant tokens have been consumed, to tell whether a construct made progress.
    pub(crate) fn position(&self) -> usize {
        self.pos
    }

    /// Consume the batch separator the parser stands at, as a keyword, and go on to the batch after
    /// it. Says whether there was one.
    pub(crate) fn bump_batch_line(&mut self) -> bool {
        if self.batch_line != Some(self.pos) {
            return false;
        }
        self.batch_line = self.input.next_batch_line(self.pos + 1);
        self.bump_keyword();
        true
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

    /// The error for a name that was needed at `position` and is not here. A clean word that may be
    /// no name there gets its own error and a quoting hint.
    pub(crate) fn name_error(&self, position: NamePosition) -> ParseError {
        match self.peek() {
            Some(token)
                if token.error().is_none()
                    && self.input.is_identifier(token)
                    && !self.input.may_be_name(token.text(), position) =>
            {
                ParseError::reserved_word_as_name(
                    token,
                    self.syntax().lexical().identifier_quotes.first().copied(),
                )
            }
            _ => self.error(Expectation::Name(position)),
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
        let opened = self.open_delimiter(delimiter)?;
        let result = self.nested(inner);
        self.close_delimiter(opened, result)
    }

    /// Consume the opener of a pair. Pair each success with
    /// [`close_delimiter`](Self::close_delimiter).
    pub(crate) fn open_delimiter(
        &mut self,
        delimiter: Delimiter,
    ) -> Result<OpenDelimiter, ParseError> {
        let at = self.next_span();
        let kind = match delimiter {
            Delimiter::Parenthesis => SyntaxKind::LParen,
        };
        if !self.eat_kind(kind) {
            return Err(self.error(Expectation::Symbol(delimiter.open())));
        }
        self.parens += 1;
        Ok(OpenDelimiter { delimiter, at })
    }

    /// Consume the closer of `opened`, given how its contents ended.
    pub(crate) fn close_delimiter(
        &mut self,
        opened: OpenDelimiter,
        contents: Result<(), ParseError>,
    ) -> Result<(), ParseError> {
        let OpenDelimiter { delimiter, at } = opened;
        let kind = match delimiter {
            Delimiter::Parenthesis => SyntaxKind::RParen,
        };
        self.parens -= 1;
        if let Err(inner_error) = contents {
            // The contents failed. If recovery will not stop at the closer, also report the closer
            // that is missing, so one mistake does not hide the other. At the token that failed, it
            // is missing only if it does not come later either: the `TRUE` of `VARCHAR(TRUE)` is
            // one mistake.
            let same_token = inner_error.span() == self.next_span();
            if self.at_kind(kind) || (same_token && !self.input.is_never_closed(at)) {
                return Err(inner_error);
            }
            self.report(inner_error);
            return Err(if same_token {
                self.closer_error(delimiter, at)
            } else {
                self.not_at_closer(delimiter, at)
            });
        }
        if self.eat_kind(kind) {
            return Ok(());
        }
        Err(self.not_at_closer(delimiter, at))
    }

    /// The error where the closer of `open` was needed. A lexical error of the next token is the
    /// mistake; it points at the opener only if that is never closed.
    fn not_at_closer(&self, delimiter: Delimiter, open: TextRange) -> ParseError {
        match self.peek().and_then(lexical_error) {
            Some(error) if self.input.is_never_closed(open) => {
                error.with_open_delimiter(open, delimiter)
            }
            Some(error) => error,
            None => self.closer_error(delimiter, open),
        }
    }

    /// The error for a closer that is missing here, whatever the next token is.
    fn closer_error(&self, delimiter: Delimiter, open: TextRange) -> ParseError {
        match self.peek() {
            None => ParseError::unclosed_delimiter(delimiter, open, self.last_consumed()),
            Some(token) => {
                let expected = Expectation::Symbol(delimiter.close());
                ParseError::unexpected_token(token, expected, self.input)
                    .with_open_delimiter(open, delimiter)
            }
        }
    }

    /// Whether the next token is a word (a keyword or an unquoted name).
    pub(crate) fn at_word(&self) -> bool {
        self.peek()
            .is_some_and(|token| token.kind() == TokenKind::Word)
    }

    pub(crate) fn at_kind(&self, kind: SyntaxKind) -> bool {
        self.peek()
            .is_some_and(|token| self.input.tree_kind(token) == TreeKind::Fixed(kind))
    }

    /// The significant token `n` places after the next one (0 is the next), without consuming it.
    /// A batch separator ends what can be seen, as the end of input does.
    pub(crate) fn nth(&self, n: usize) -> Option<Token<'a>> {
        self.token_at(self.pos + n)
    }

    /// The significant token at the position `index`, unless a batch separator hides it.
    fn token_at(&self, index: usize) -> Option<Token<'a>> {
        if self.batch_line.is_some_and(|line| index >= line) {
            return None;
        }
        self.input.nth(index)
    }

    /// The syntax being parsed with. It outlives the parser's own borrow, so it can be held while the
    /// parser is advanced.
    pub(crate) fn syntax(&self) -> &'a crate::Syntax {
        self.input.syntax()
    }

    /// The next significant token, without consuming it.
    pub(crate) fn peek(&self) -> Option<Token<'a>> {
        self.nth(0)
    }

    /// Consume the next token if it is not a word, with the kind it has wherever it is consumed
    /// (punctuation, an operator, a literal), and say whether it was. A word's kind is the
    /// grammar's choice (D91), so a word is left where it is: consume it with
    /// [`bump_keyword`](Self::bump_keyword) or [`bump_name`](Self::bump_name).
    pub(crate) fn eat_fixed(&mut self) -> bool {
        match self.peek().map(|token| self.input.tree_kind(token)) {
            Some(TreeKind::Fixed(kind)) => {
                self.bump_as(kind);
                true
            }
            Some(TreeKind::Word) | None => false,
        }
    }

    /// Consume the next token if it is one of `kind`, and say whether it was. A word has no kind of
    /// its own, so it is never consumed here.
    pub(crate) fn eat_kind(&mut self, kind: SyntaxKind) -> bool {
        self.at_kind(kind) && self.eat_fixed()
    }

    /// Consume the next token as a keyword of the construct being parsed.
    pub(crate) fn bump_keyword(&mut self) {
        self.bump_as(SyntaxKind::Keyword);
    }

    /// Consume one token of an operator's form: a word in it is a keyword of the operator, and a
    /// symbol keeps its kind.
    pub(crate) fn bump_operator_part(&mut self) {
        if !self.eat_fixed() {
            self.bump_keyword();
        }
    }

    /// Consume a name token. A name is always an `Identifier` or `QuotedIdentifier` in the tree, even
    /// when its spelling is a reserved word of the standard, so semantic code can find names by kind.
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
        if let Some(token) = self.peek() {
            self.events.push(Event::Token { kind });
            self.brackets.see(token.kind(), self.pos);
            self.pos += 1;
        }
    }

    /// Whether `token` can stand as a name at `position`: a quoted name anywhere, a word where the
    /// dialect's words say. A token carrying a lexical error never can.
    pub(crate) fn is_name(&self, token: Token<'a>, position: NamePosition) -> bool {
        token.error().is_none()
            && ((self.input.is_identifier(token) && self.input.may_be_name(token.text(), position))
                || token.kind() == TokenKind::QuotedIdentifier)
    }

    /// Whether the token `offset` places after the next one can stand as a name at `position`.
    pub(crate) fn at_name(&self, offset: usize, position: NamePosition) -> bool {
        self.nth(offset)
            .is_some_and(|token| self.is_name(token, position))
    }

    /// Whether the token `offset` places after the next one can follow a dot in a path whose first
    /// name stands at `first`: a name there, or a label, which nothing else can be mistaken for. The
    /// parts of a setting's name are no labels.
    pub(crate) fn at_name_after_dot(&self, offset: usize, first: NamePosition) -> bool {
        self.at_name(offset, first.after_dot())
            || (first != NamePosition::Setting && self.at_name(offset, NamePosition::Label))
    }

    /// Whether the next token can be a name at `position` where none has to stand: an alias without
    /// `AS`, or a column's type. That is stricter than a name in a dialect that goes by the class of
    /// a word: one it reserves (`LEFT`, `WINDOW`, `UNION`) is more likely what follows, such as the
    /// next clause.
    pub(crate) fn at_optional_name(&self, position: NamePosition) -> bool {
        self.peek().is_some_and(|token| {
            self.is_name(token, position)
                && (token.kind() == TokenKind::QuotedIdentifier
                    || (self.syntax().words()).may_be_optional_name(token.text(), position))
        })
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
    pub(crate) fn last_consumed(&self) -> Option<Token<'a>> {
        self.pos
            .checked_sub(1)
            .and_then(|index| self.input.nth(index))
    }

    pub(crate) fn start(&mut self, kind: SyntaxKind) {
        self.events.push(Event::Start(kind));
        self.open += 1;
    }

    /// Start a node of `kind` at an earlier `checkpoint` and leave it open: an infix hook's node,
    /// which holds the operand before the hook. Like [`start_at`](Self::start_at), it shifts only
    /// the events since the checkpoint.
    pub(crate) fn open_at(&mut self, checkpoint: usize, kind: SyntaxKind) {
        self.insert_start(checkpoint, kind);
        self.open += 1;
    }

    fn insert_start(&mut self, checkpoint: usize, kind: SyntaxKind) {
        self.events.insert(checkpoint, Event::Start(kind));
        if let Some(read) = &mut self.read_back {
            read.forget_from(checkpoint);
        }
    }

    /// Close the nodes a failed production left open, down to `open` of them.
    pub(crate) fn finish_down_to(&mut self, open: usize) {
        while self.open > open {
            self.finish_failed();
        }
    }

    /// Close a node whose contents failed: the tree needs it closed, but it is not a finished one.
    pub(crate) fn finish_failed(&mut self) {
        let before = self.events.len();
        if self.failed.end != before {
            self.failed = before..before;
        }
        self.finish();
        self.failed.end = self.events.len();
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
        self.insert_start(checkpoint, kind);
        self.events.push(Event::Finish);
    }

    /// Reopen the node the last event finished, so that what is parsed next joins it, and say
    /// whether there was one; close it again with [`finish`](Self::finish). This is how a chain of
    /// same-level operators stays one flat node (M20-15): the node [`start_at`](Self::start_at)
    /// built around the chain so far takes the next operator and operand too.
    pub(crate) fn reopen_last(&mut self) -> bool {
        if self.events.last() != Some(&Event::Finish) {
            return false;
        }
        self.events.pop();
        self.open += 1;
        true
    }

    /// Whether the significant token `n` places ahead is the word `spelling`, whatever its keyword
    /// class. For words a grammar uses in one place but a dialect need not reserve.
    pub(crate) fn nth_is_word(&self, n: usize, spelling: &str) -> bool {
        self.nth(n).is_some_and(|token| {
            token.error().is_none()
                && token.kind() == TokenKind::Word
                && token.text().eq_ignore_ascii_case(spelling)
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
        self.guard_item(mode, |_| false, stop, inner);
    }

    /// Like [`guard`](Self::guard), for an item of a list. A skip also ends at a token `next_item`
    /// accepts (a comma, a join), but not inside a bracket the failed item opened: a comma there
    /// separates parts of that item. `stop` ends it even there, so a bracket that is never closed
    /// does not hide the clauses after it.
    pub(crate) fn guard_item(
        &mut self,
        mode: Recover,
        next_item: impl Fn(&Self) -> bool,
        stop: impl Fn(&Self) -> bool,
        inner: impl FnOnce(&mut Self) -> Result<(), ParseError>,
    ) {
        let mark = self.mark();
        if let Err(error) = inner(self) {
            self.recover(&mark, error, mode, next_item, stop);
        }
    }

    /// Skip the next token, and then up to a token `stop` accepts, with no error: what is skipped
    /// belongs to a construct whose error is reported.
    pub(crate) fn skip(&mut self, mode: Recover, stop: impl Fn(&Self) -> bool) {
        self.recover_to(mode, |_| false, stop, self.pos);
    }

    /// Where a construct that may fail begins, for [`recover`](Self::recover).
    pub(crate) fn mark(&self) -> Mark {
        Mark {
            open: self.open,
            position: self.pos,
        }
    }

    /// Report `error`, close the nodes left open since `mark`, and skip to where the parse goes on
    /// (see [`guard_item`](Self::guard_item)).
    pub(crate) fn recover(
        &mut self,
        mark: &Mark,
        error: ParseError,
        mode: Recover,
        next_item: impl Fn(&Self) -> bool,
        stop: impl Fn(&Self) -> bool,
    ) {
        self.report(error);
        self.finish_down_to(mark.open);
        self.recover_to(mode, next_item, stop, mark.position);
    }

    /// Skip tokens into one `Error` node up to a token `stop` accepts, or `next_item` outside the
    /// brackets left open by the failed production, which began at the position `start`. A nested
    /// `(` ... `)` is skipped whole when `mode` tracks parentheses. A `)` that closes one of the
    /// production's own is skipped too; any other unmatched `)` ends the skip, since it closes
    /// something the caller is inside, even if a `[` is still open.
    /// A production that consumed nothing forces the first token to be skipped even if it is a stop
    /// token, for modes that must advance.
    fn recover_to(
        &mut self,
        mode: Recover,
        next_item: impl Fn(&Self) -> bool,
        stop: impl Fn(&Self) -> bool,
        start: usize,
    ) {
        let no_progress = self.pos == start;
        let track_parens = mode != Recover::Statement;
        let force_first = no_progress && mode != Recover::Item;
        let mut parens = 0_usize;
        let mut skipped = false;
        while let Some(token) = self.peek() {
            let forced = force_first && !skipped;
            let closes_enclosing = track_parens
                && self.parens > 0
                && token.kind() == TokenKind::RParen
                && !self.brackets.paren_since(start);
            let item_ends =
                closes_enclosing || (!self.brackets.any_since(start) && next_item(self));
            if !forced && parens == 0 && (item_ends || stop(self)) {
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
                self.errors.push(error);
            }
            if track_parens {
                match token.kind() {
                    TokenKind::LParen => parens += 1,
                    TokenKind::RParen => parens = parens.saturating_sub(1),
                    _ => {}
                }
            }
            self.bump_skipped();
        }
        if skipped {
            self.finish();
        }
    }

    /// Consume a token recovery skips. Recovery is the grammar position that consumes it, so it
    /// chooses a skipped word's kind (D91): a keyword if the dialect reserves the word, otherwise a
    /// name. The tree marks the skip with its `Error` node.
    fn bump_skipped(&mut self) {
        if self.eat_fixed() {
            return;
        }
        if self.peek().is_some_and(|token| {
            self.syntax().words().keyword_class(token.text()) == Some(KeywordClass::Reserved)
        }) {
            self.bump_keyword();
        } else {
            self.bump_name();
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
        | Shape::PrefixedWord(_)
        | Shape::Unterminated(_) => false,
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
            | Shape::PrefixedWord(_)
            | Shape::Unterminated(_) => false,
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
            | Shape::PrefixedWord(_)
            | Shape::Unterminated(_) => false,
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
            | Shape::PrefixedWord(_)
            | Shape::Unterminated(_) => false,
        }
}

/// Whether `token` is a literal (of any shape, a length included) or a quoted name, whose text is
/// data and never a keyword, an operator or punctuation.
pub(crate) fn is_quoted_or_literal(token: Token<'_>) -> bool {
    match token.shape() {
        Shape::Number(_) | Shape::String(_) | Shape::Parameter(_) | Shape::QuotedIdentifier(_) => {
            true
        }
        Shape::Plain | Shape::PrefixedWord(_) | Shape::Unterminated(_) => false,
    }
}

/// The lexical error carried by `token`, if any, as a parse error spanning the whole token.
pub(crate) fn lexical_error(token: Token<'_>) -> Option<ParseError> {
    let error = ParseError::from(LexError {
        kind: token.error()?,
        span: token.span(),
    });
    Some(match token.shape() {
        Shape::Unterminated(missing) => match missing.text(token.text()) {
            Some(closer) => error.with_missing_closer(closer),
            None => error,
        },
        Shape::Plain
        | Shape::Number(_)
        | Shape::String(_)
        | Shape::QuotedIdentifier(_)
        | Shape::Parameter(_)
        | Shape::PrefixedWord(_) => error,
    })
}
