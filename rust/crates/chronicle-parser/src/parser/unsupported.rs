//! Whether what stopped a parse is a construct the dialect lists as not supported yet, and giving
//! up the statement it is in (D93).
//!
//! The list is asked only where an error is reported ([`Parser::report`]), so SQL that parses pays
//! for the few positions of [`Began`] and nothing else. What the parser is inside of, and what it
//! has just finished, is read back from the events. The reading goes on from where the last one
//! ended, so a text with thousands of mistakes is not read again for each.

use super::{Parser, Recover, is_quoted_or_literal};
use crate::spec::{UnsupportedPlace, UnsupportedSpec};
use crate::{Event, ParseError};
use chronicle_lexer::{TextRange, Token, TokenKind};
use chronicle_syntax::SyntaxKind;

#[cfg(test)]
thread_local! {
    /// How many events were read back.
    pub(crate) static EVENTS_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Where the parts of a statement that have no node of their own last began, as positions.
#[derive(Debug, Default)]
pub(super) struct Began {
    statement: usize,
    operand: Option<usize>,
    /// The operand before that one: the call in `ANY(SELECT ..)`, which fails where its first
    /// argument begins.
    outer_operand: Option<usize>,
    /// Where an operand last ended.
    after_operand: Option<usize>,
    table: Option<usize>,
}

/// The nodes open at one place in the events, outermost first.
#[derive(Debug, Default)]
pub(super) struct ReadBack {
    /// How many events were read.
    upto: usize,
    open: Vec<OpenNode>,
}

#[derive(Debug, Clone, Copy)]
struct OpenNode {
    kind: SyntaxKind,
    /// The index of the event that starts it.
    at: usize,
}

impl ReadBack {
    /// Read `events` on, up to the one at `to`.
    fn read_to(&mut self, events: &[Event], to: usize) {
        #[cfg(test)]
        EVENTS_READ.set(EVENTS_READ.get() + to.saturating_sub(self.upto));
        for (at, event) in events.iter().enumerate().take(to).skip(self.upto) {
            match event {
                Event::Start(kind) => self.open.push(OpenNode { kind: *kind, at }),
                Event::Finish => {
                    self.open.pop();
                }
                Event::Token { .. } => {}
            }
        }
        self.upto = self.upto.max(to);
    }

    /// Forget what was read from `checkpoint` on, where an event was inserted. The events since a
    /// checkpoint are whole nodes, so every node open there is still in `open`.
    pub(super) fn forget_from(&mut self, checkpoint: usize) {
        if checkpoint < self.upto {
            self.open.retain(|node| node.at < checkpoint);
            self.upto = checkpoint;
        }
    }
}

/// The nodes open at a place after the one a [`ReadBack`] stands at.
struct OpenNodes<'r> {
    read: &'r [OpenNode],
    since: Vec<SyntaxKind>,
}

impl OpenNodes<'_> {
    fn innermost(&self) -> Option<SyntaxKind> {
        let read = self.read.last().map(|node| node.kind);
        self.since.last().copied().or(read)
    }

    fn close(&mut self) -> Option<SyntaxKind> {
        if let Some(kind) = self.since.pop() {
            return Some(kind);
        }
        let (last, rest) = self.read.split_last()?;
        self.read = rest;
        Some(last.kind)
    }
}

/// What is around the place between two tokens.
struct Around {
    /// The innermost node open there that holds the token before.
    inside: Option<SyntaxKind>,
    /// The nodes that end between the two tokens.
    after: Vec<SyntaxKind>,
}

impl Parser<'_> {
    /// A statement begins at the next token.
    pub(crate) fn begin_statement(&mut self) {
        self.began.statement = self.pos;
    }

    /// An operand begins at the next token.
    pub(crate) fn begin_operand(&mut self) {
        self.began.outer_operand = self.began.operand.replace(self.pos);
    }

    /// An operand has just ended, so an operator may follow.
    pub(crate) fn end_operand(&mut self) {
        self.began.after_operand = Some(self.pos);
    }

    /// A table of a `FROM` begins at the next token.
    pub(crate) fn begin_table(&mut self) {
        self.began.table = Some(self.pos);
    }

    /// Stop reading the statement: it goes on with something the dialect does not read yet. Every
    /// production sees the end of input until [`end_statement`](Self::end_statement), and what they
    /// report of that is dropped.
    pub(super) fn give_up_statement(&mut self) {
        self.given_up = true;
        self.batch_line = Some(self.pos);
    }

    /// End the statement that began last. If the parser gave it up, the rest of it is skipped up to
    /// a token `stop` accepts, with no error but its lexical ones.
    pub(crate) fn end_statement(&mut self, stop: impl Fn(&Self) -> bool) {
        if !self.given_up {
            return;
        }
        self.given_up = false;
        self.batch_line = self.input.next_batch_line(self.pos);
        self.recover_to(Recover::Statement, |_| false, stop, self.began.statement);
    }

    /// The warning to report in place of `error`, if what it stopped at is a construct the dialect
    /// lists: one whose words hold the next token, or end directly before it where the construct can
    /// go on. The longest is chosen, then the one that begins first.
    pub(super) fn unsupported_for(&mut self, error: &ParseError) -> Option<ParseError> {
        let listed = self.syntax().unsupported();
        let longest = listed.iter().map(|spec| spec.begins.len()).max()?;
        if !error.kind().rejects_what_comes_next() || error.span() != self.next_span() {
            return None;
        }
        let may_go_on = self.may_go_on();
        let first = self.pos.saturating_sub(longest).max(self.began.statement);
        let mut found: Option<(&UnsupportedSpec, TextRange)> = None;
        for at in first..=self.pos {
            for spec in listed {
                let length = spec.begins.len();
                let end = at + length;
                if end < self.pos
                    || (end == self.pos && !may_go_on)
                    || found.is_some_and(|(longer, _)| longer.begins.len() >= length)
                {
                    continue;
                }
                if let Some(span) = self.span_of(spec, at)
                    && self.stands(spec.place, at, first)
                {
                    found = Some((spec, span));
                }
            }
        }
        let (spec, span) = found?;
        Some(ParseError::not_supported_yet(
            &spec.begins,
            self.syntax().label(),
            span,
        ))
    }

    /// Whether the next token can belong to a construct whose first words end before it. If not,
    /// those words were read as something else, such as a name, and the mistake is another.
    fn may_go_on(&self) -> bool {
        self.peek().is_some_and(|token| {
            let ends_part = matches!(
                token.kind(),
                TokenKind::RParen | TokenKind::RBracket | TokenKind::Comma
            );
            !ends_part && !self.input.ends_statement(self.pos, token)
        })
    }

    /// The words `spec` begins with, if they are the tokens from the position `at` on.
    fn span_of(&self, spec: &UnsupportedSpec, at: usize) -> Option<TextRange> {
        let mut span: Option<TextRange> = None;
        for (offset, part) in spec.begins.parts().iter().enumerate() {
            let token: Token<'_> = self.token_at(at + offset)?;
            if token.error().is_some() || is_quoted_or_literal(token) || !part.matches(token.text) {
                return None;
            }
            span = Some(span.map_or(token.span, |span| span.cover(token.span)));
        }
        span
    }

    /// Whether the position `at` is a `place`. No position before `first` will be asked about.
    fn stands(&mut self, place: UnsupportedPlace, at: usize, first: usize) -> bool {
        let began = &self.began;
        match place {
            UnsupportedPlace::Statement => began.statement == at,
            UnsupportedPlace::Operand => {
                began.operand == Some(at) || began.outer_operand == Some(at)
            }
            UnsupportedPlace::AfterOperand => began.after_operand == Some(at),
            UnsupportedPlace::Table => began.table == Some(at),
            UnsupportedPlace::Inside(kind) => self.around(at, first).inside == Some(kind),
            UnsupportedPlace::After(kind) => self.around(at, first).after.contains(&kind),
        }
    }

    /// What is around the place before the token at the position `at`.
    fn around(&mut self, at: usize, first: usize) -> Around {
        let settled = self.after_token_before(first);
        let from = self.after_token_before(at);
        let to = if at == self.pos {
            self.events_before_failure()
        } else {
            self.after_token_before(at + 1) - 1
        };
        let read = self.read_back.get_or_insert_default();
        read.read_to(&self.events, settled);
        let mut open = OpenNodes {
            read: &read.open,
            since: Vec::new(),
        };
        let mut inside = None;
        let mut after = Vec::new();
        #[cfg(test)]
        EVENTS_READ.set(EVENTS_READ.get() + to.saturating_sub(read.upto));
        for (index, event) in self.events.iter().enumerate().take(to).skip(read.upto) {
            if index == from {
                inside = Some(open.innermost());
            }
            match event {
                Event::Start(kind) => open.since.push(*kind),
                Event::Finish => {
                    let closed = open.close();
                    if index >= from {
                        after.extend(closed);
                    }
                }
                Event::Token { .. } => {}
            }
        }
        Around {
            inside: inside.unwrap_or_else(|| open.innermost()),
            after,
        }
    }

    /// The index of the event after the token before the position `at`, or 0 for the first token.
    fn after_token_before(&self, at: usize) -> usize {
        let tokens = self.events.iter().enumerate().rev();
        tokens
            .filter(|(_, event)| matches!(event, Event::Token { .. }))
            .nth(self.pos - at)
            .map_or(0, |(index, _)| index + 1)
    }

    /// How many events there were before the nodes of the production that has just failed were
    /// closed: those are not finished.
    fn events_before_failure(&self) -> usize {
        if self.failed.end == self.events.len() {
            self.failed.start
        } else {
            self.events.len()
        }
    }
}
