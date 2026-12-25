//! Whether what stopped a parse is a construct the dialect lists as not supported yet, and giving
//! up the statement it is in (D93).
//!
//! The list is asked only where an error is reported ([`Parser::report`]), so SQL that parses pays
//! for the few positions of [`Began`] and nothing else. What the parser is inside of, and what it
//! has just finished, is read back from the events. The reading goes on from where the last one
//! ended, so a text with thousands of mistakes is not read again for each.

use super::{Parser, Recover, is_quoted_or_literal};
use crate::operator_form::Part;
use crate::operators::OpKind;
use crate::spec::{UnsupportedPlace, UnsupportedSpec};
use crate::{Event, Expectation, Keyword, NamePosition, ParseError};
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
    since: Vec<OpenNode>,
}

impl OpenNodes<'_> {
    /// Close the innermost one.
    fn close(&mut self) -> Option<OpenNode> {
        if let Some(node) = self.since.pop() {
            return Some(node);
        }
        let (last, rest) = self.read.split_last()?;
        self.read = rest;
        Some(*last)
    }
}

/// What is around the place between two tokens.
struct Around {
    /// The innermost node that holds the token before and has not ended.
    inside: Option<OpenNode>,
    /// The nodes that end between the two tokens.
    after: Vec<OpenNode>,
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
        let longest = listed
            .iter()
            .map(|spec| spec.construct.begins().len())
            .max()?;
        if !error.kind().rejects_what_comes_next() || error.span() != self.next_span() {
            return None;
        }
        // One that never began, because nothing here can begin it.
        if error.expected().is_some_and(is_operand) && self.began.operand != Some(self.pos) {
            self.begin_operand();
        }
        let may_go_on = self.may_go_on(self.pos);
        let first = self.pos.saturating_sub(longest).max(self.began.statement);
        let mut found: Option<(&UnsupportedSpec, TextRange)> = None;
        for at in first..=self.pos {
            for spec in listed {
                let length = spec.construct.begins().len();
                let end = at + length;
                if end < self.pos
                    || (end == self.pos && !may_go_on)
                    || found.is_some_and(|(longer, _)| longer.construct.begins().len() >= length)
                {
                    continue;
                }
                if let Some(span) = self.span_of(spec, at)
                    && self.fits_before(spec, end)
                    && self.stands(spec.place, at, first)
                {
                    found = Some((spec, span));
                }
            }
        }
        let (spec, span) = found?;
        Some(ParseError::not_supported_yet(
            spec.construct.clone(),
            self.syntax().label(),
            span,
        ))
    }

    /// Whether the token at `position` can belong to a construct whose first words end before it. If
    /// not, those words were read as something else, such as a name, and the mistake is another.
    fn may_go_on(&self, position: usize) -> bool {
        self.token_at(position).is_some_and(|token| {
            let ends_part = matches!(
                token.kind(),
                TokenKind::RParen | TokenKind::RBracket | TokenKind::Comma
            );
            !ends_part && !self.input.ends_statement(position, token)
        })
    }

    /// Whether the token at the position `next` can follow the words of `spec`. Where the last of
    /// them says what comes next, another token, or none, shows a mistake: a word that is no alias
    /// after the alias word (`INSERT INTO t AS SELECT ..`), and an operator that begins no operand
    /// after an operator (`&&`, where `&` is listed).
    fn fits_before(&self, spec: &UnsupportedSpec, next: usize) -> bool {
        let syntax = self.syntax();
        let is_operator = |token: Token<'_>| token.kind() == TokenKind::Operator;
        let fits: &dyn Fn(Token<'_>) -> bool = match spec.construct.begins().parts().last() {
            Some(Part::Word(word)) if syntax.structure().alias_word.as_ref() == Some(word) => {
                &|token| token.kind() != TokenKind::Word || self.is_name(token, NamePosition::Alias)
            }
            Some(Part::Symbol(_)) if self.token_at(next - 1).is_some_and(is_operator) => {
                &|token| !is_operator(token) || self.is_prefix(token)
            }
            _ => return true,
        };
        self.may_go_on(next) && self.token_at(next).is_some_and(fits)
    }

    /// Whether the operator `token` can stand before its operand, read already or listed.
    fn is_prefix(&self, token: Token<'_>) -> bool {
        let syntax = self.syntax();
        let operators = syntax.operators();
        let is_listed = |spec: &UnsupportedSpec| {
            let first = spec.construct.begins().parts().first();
            spec.place == UnsupportedPlace::Operand
                && first.is_some_and(|first| first.matches(token.text()))
        };
        operators
            .longest_match(OpKind::Prefix, &[token.text()])
            .is_some()
            || syntax.unsupported().iter().any(is_listed)
    }

    /// The words `spec` begins with, if they are the tokens from the position `at` on.
    fn span_of(&self, spec: &UnsupportedSpec, at: usize) -> Option<TextRange> {
        let mut span: Option<TextRange> = None;
        for (offset, part) in spec.construct.begins().parts().iter().enumerate() {
            let token: Token<'_> = self.token_at(at + offset)?;
            if token.error().is_some() || is_quoted_or_literal(token) || !part.matches(token.text())
            {
                return None;
            }
            span = Some(span.map_or(token.span(), |span| span.cover(token.span())));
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
            UnsupportedPlace::Inside(kind) => self.is_inside(at, first, kind, None),
            UnsupportedPlace::InsideWith(kind, word) => self.is_inside(at, first, kind, Some(word)),
            UnsupportedPlace::After(kind) => self.is_after(at, first, kind, None),
            UnsupportedPlace::AfterWith(kind, word) => self.is_after(at, first, kind, Some(word)),
            UnsupportedPlace::AfterEndingIn(kind, last) => {
                // The inner node ends first.
                let after = self.around(at, first).after;
                let mut kinds = after.iter().map(|node| node.kind);
                kinds.any(|ended| ended == last) && kinds.any(|ended| ended == kind)
            }
        }
    }

    fn is_inside(
        &mut self,
        at: usize,
        first: usize,
        kind: SyntaxKind,
        with: Option<Keyword>,
    ) -> bool {
        let inside = self.around(at, first).inside;
        inside.is_some_and(|node| self.is_node(node, kind, with))
    }

    fn is_after(
        &mut self,
        at: usize,
        first: usize,
        kind: SyntaxKind,
        with: Option<Keyword>,
    ) -> bool {
        let after = self.around(at, first).after;
        after.iter().any(|node| self.is_node(*node, kind, with))
    }

    /// Whether `node` is of this kind and holds the word `with`, if one is given.
    fn is_node(&self, node: OpenNode, kind: SyntaxKind, with: Option<Keyword>) -> bool {
        node.kind == kind && with.is_none_or(|word| self.holds(node, word))
    }

    /// Whether `word` was read as a keyword in `node`, and not in a node inside it.
    fn holds(&self, node: OpenNode, word: Keyword) -> bool {
        let events = &self.events[node.at + 1..];
        #[cfg(test)]
        EVENTS_READ.set(EVENTS_READ.get() + events.len());
        let is_token = |event: &&Event| matches!(event, Event::Token { .. });
        let mut position = self.pos - events.iter().filter(is_token).count();
        let mut depth = 0_usize;
        for event in events {
            match event {
                Event::Start(_) => depth += 1,
                Event::Finish if depth == 0 => return false,
                Event::Finish => depth -= 1,
                Event::Token { kind } => {
                    if depth == 0
                        && *kind == SyntaxKind::Keyword
                        && (self.token_at(position))
                            .is_some_and(|token| word.as_str().eq_ignore_ascii_case(token.text()))
                    {
                        return true;
                    }
                    position += 1;
                }
            }
        }
        false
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
        let mut after = Vec::new();
        #[cfg(test)]
        EVENTS_READ.set(EVENTS_READ.get() + to.saturating_sub(read.upto));
        for (index, event) in self.events.iter().enumerate().take(to).skip(read.upto) {
            match event {
                Event::Start(kind) => open.since.push(OpenNode {
                    kind: *kind,
                    at: index,
                }),
                Event::Finish => {
                    let closed = open.close();
                    if index >= from {
                        after.extend(closed);
                    }
                }
                Event::Token { .. } => {}
            }
        }
        // A node that starts here is one the words begin, and not around them.
        let mut inside = open.close();
        while inside.is_some_and(|node| node.at >= from) {
            inside = open.close();
        }
        Around { inside, after }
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

/// Whether what was needed is an operand, or may begin with one.
fn is_operand(expected: &Expectation) -> bool {
    match expected {
        Expectation::Expression | Expectation::SelectItem => true,
        Expectation::Either { what, .. } => is_operand(what),
        _ => false,
    }
}
