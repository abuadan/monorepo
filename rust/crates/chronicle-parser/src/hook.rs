//! Syntax hooks: the grammar a dialect adds, as typed Rust code (D73).
//!
//! A hook is one construct: the words it begins with ([`SyntaxHook::first_words`]), which the
//! engine dispatches on, and the code that parses it ([`SyntaxHook::parse`]) through a
//! [`ParserApi`]. Nothing links a hook by a name string: the dialect builder registers the hook's
//! value (`.statement(PragmaStatement)`), and the node kind the hook builds comes from its type
//! (`p.node_self()`), allocated when the dialect is built.
//!
//! The same type later lowers its own node (`LowerHook`, D21): lowering is a separate trait
//! registered on the same type, so adding it changes nothing here.
//!
//! The engine keeps these guarantees at a hook's calls to its [`ParserApi`]. Every call that reads
//! or consumes input returns a `Result`, so a misused parser ends the hook at its next call,
//! through its `?`. The engine sees only those calls: a loop that never calls the parser, or calls
//! only [`ParserApi::node`], [`ParserApi::node_self`] or [`ParserApi::expected`], is not stopped,
//! and neither is recursion in the hook's own code. The string-named extensions of the `Rule`
//! interpreter ([`ParserExtension`](crate::extension::ParserExtension)) keep no progress budget;
//! M20-03 deletes them.
//!
//! - **The parse ends.** [`ParserApi::bump`] at the end of input fails expecting
//!   [`Expectation::AnyToken`], so a loop that skips to a token that never comes ends. After
//!   [`NO_PROGRESS_BUDGET`] calls at one position without consuming a token, every call fails
//!   with `HookMadeNoProgress` ([`NoProgress::LoopedInPlace`]), so a loop that keeps calling the
//!   parser without consuming ends too. A hook chosen by its first words that returns having
//!   consumed nothing is reported (`HookMadeNoProgress`, [`NoProgress::ConsumedNothing`]) and
//!   skipped.
//! - **Balanced events.** Nodes are opened only by [`ParserApi::wrap`], which closes what it opens
//!   on success and on failure. A building block that fails closes what it opened, so a hook may
//!   drop its error and go on.
//! - **One node holds it all.** Everything a hook consumes lies in one outermost node that the hook
//!   opens itself with [`ParserApi::wrap`]; a node a building block opens is the grammar's and does
//!   not count. A hook that returns `Ok` with a token outside that node is reported
//!   (`HookMadeNoNode`): lowering reads and reports nodes, so the token would be lost without a
//!   word.
//! - **Bounded nesting.** Each [`ParserApi::wrap`] and each building block that can contain a hook
//!   ([`ParserApi::expr`], [`ParserApi::operand`], [`ParserApi::query`], [`ParserApi::data_type`],
//!   [`ParserApi::table_reference`], [`ParserApi::clauses`]) counts against the parser's nesting
//!   limit, as the core grammar's nesting does, so a hook that recurses through any of them fails
//!   with `NestingTooDeep` instead of overflowing the stack. A hook whose own code recurses
//!   through none of them is not counted.
//! - **No silent kinds.** [`ParserApi::node_self`] is the hook's own kind, and a core kind is
//!   named directly (`SyntaxKind::WhereClause`). [`ParserApi::node`] for a type the dialect does
//!   not register fails with `HookNodeNotRegistered`, and so does [`ParserApi::wrap`] with a
//!   number the dialect did not allocate.
//! - **The grammar chooses a word's kind** (D91). A word is consumed as a keyword
//!   ([`ParserApi::bump_keyword`], or [`ParserApi::eat`] and [`ParserApi::expect`] with a word) or
//!   as a name ([`ParserApi::bump_name`]); [`ParserApi::bump`] on a word fails with
//!   `WordWithoutKind`.
//! - **Exact spans.** A failure is a typed error at the next token, with the span rules of every
//!   parse error: the token found, or zero-width after the last significant token when input
//!   ended.
//! - **Recovery.** After an error, parsing resumes where the grammar knows a start: a statement, a
//!   clause, a join, or the next item of a select list or of `FROM`. Hooks are chosen there by
//!   their first words, and the words of statement, query term, clause and join hooks are
//!   themselves stops. An error inside an expression or a table factor is recovered at the item
//!   that holds it.
//!
//! # Places
//!
//! The dialect builder registers a hook at one place ([`HookPlace`]): `.statement(H)`,
//! `.clause::<Owner>(H, After(..))`, `.expression(H)`, `.prefix(level, H)`, `.infix(level, H)`,
//! `.postfix(level, H)`, `.table_factor(H)`, `.join(H)`, `.query_term(H)`. An infix or postfix
//! hook runs after its left operand is parsed; the first node it opens holds that operand.
//!
//! ```
//! use chronicle_parser::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
//! use chronicle_parser::operator_form::Word;
//! use chronicle_parser::spec::{NamePosition, Terminal};
//!
//! /// `VACUUM [schema]`.
//! #[derive(Debug)]
//! struct Vacuum;
//!
//! impl SyntaxHook for Vacuum {
//!     fn first_words(&self) -> FirstWords {
//!         FirstWords::word(Word::other("VACUUM"))
//!     }
//!
//!     fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported> {
//!         p.wrap(p.node_self(), |p| {
//!             p.expect(&Terminal::Word(Word::other("VACUUM")))?;
//!             if p.at_bare_word()? {
//!                 p.name_path(NamePosition::Schema)?;
//!             }
//!             Ok(())
//!         })
//!     }
//! }
//! ```

mod place;

pub use place::{After, Before, First, HookClause, HookPlace, HookType, SlotOwner, SlotPlace};

use crate::expectation::Expectation;
use crate::operator_form::Word;
use crate::parser::Parser;
use crate::spec::{NamePosition, Terminal};
use crate::{NoProgress, ParseError};
use chronicle_lexer::{Token, TokenKind};
use chronicle_syntax::SyntaxKind;
use std::fmt;
use std::sync::Arc;

/// One construct's grammar: the words it begins with, and how it parses.
///
/// A hook is a value registered with the dialect builder; its type identifies it, so a hook needs
/// no name string. Implementations hold no parse state: `parse` takes `&self`, and the same hook
/// parses every occurrence, on any thread.
pub trait SyntaxHook: Send + Sync + fmt::Debug + 'static {
    /// The words the construct begins with. The engine chooses the hook when the next tokens are
    /// these words; a prefix of them (the first word alone) also chooses it, so the hook reports
    /// what it needed next.
    fn first_words(&self) -> FirstWords;

    /// Parse the construct from its first word, all of it inside one [`ParserApi::wrap`]: a token
    /// left outside that node is an error (`HookMadeNoNode`). On failure, return the [`Reported`] the
    /// [`ParserApi`] gave for the error; the engine reports it and recovers.
    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported>;
}

/// The words a hook begins with, in order. Never empty: it starts from one word.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FirstWords(Vec<Word>);

impl FirstWords {
    /// A construct that begins with `first`.
    pub fn word(first: impl Into<Word>) -> Self {
        Self(vec![first.into()])
    }

    /// The word that comes next.
    pub fn then(mut self, next: impl Into<Word>) -> Self {
        self.0.push(next.into());
        self
    }

    /// The words, first to last. Never empty.
    pub fn words(&self) -> &[Word] {
        &self.0
    }

    /// The words as terminals, for dispatch.
    pub(crate) fn terminals(&self) -> Vec<Terminal> {
        self.0.iter().cloned().map(Terminal::Word).collect()
    }
}

/// Proof that a hook's error was built by its parser: it holds that error. Only a [`ParserApi`]
/// makes one, so a hook cannot fail without saying what it expected; return it to fail with that
/// error.
#[must_use = "return it from the hook to fail with the error it holds"]
#[derive(Debug, PartialEq, Eq)]
pub struct Reported(ParseError);

impl Reported {
    fn new(error: ParseError) -> Self {
        Self(error)
    }

    /// The error the hook failed with, for the parser to report.
    pub(crate) fn into_error(self) -> ParseError {
        self.0
    }
}

/// What a hook can see and do while it parses: peek and consume tokens, parse the grammar's
/// building blocks, open nodes, and fail with an [`Expectation`].
///
/// It is the parser itself, lent to the hook for the length of one construct. Every call that
/// reads or consumes input returns a `Result`, so that a misused parser ends the hook through its
/// `?`: consuming past the end of input, consuming a word without choosing its kind, or calling
/// the parser more than [`NO_PROGRESS_BUDGET`] times without consuming a token.
pub struct ParserApi<'p> {
    parser: Parser<'p>,
    /// The type of the hook the parser is lent to: it owns a slot set, and errors about how it
    /// uses the parser name it.
    hook: HookType,
    /// The node kind allocated for that hook's type.
    kind: SyntaxKind,
    /// Calls made since the parser last consumed a token.
    calls: Budget,
    /// Where the operand on the hook's left began, until the hook opens the node that holds it.
    left: Option<usize>,
    /// How tightly [`operand`](Self::operand) binds: 0, the loosest, for a hook with no level.
    operand_power: u8,
    /// The first outermost node the hook opened itself.
    own_node: OwnNode,
}

/// The first outermost node a hook opened with [`ParserApi::wrap`], in parser positions. A node a
/// building block opens is the grammar's, and does not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OwnNode {
    Unopened,
    Open { from: usize },
    Closed { from: usize, to: usize },
}

/// How the engine starts a hook, which its place decides.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Entry {
    /// At its first word, with nothing before it.
    Start,
    /// At its first word; the operand on its right binds with this power.
    Prefix { operand_power: u8 },
    /// After an operand that began at the checkpoint `left`.
    AfterOperand { left: usize, operand_power: u8 },
}

/// What a hook gives back when it returns: the parser, and the node that should hold everything
/// the hook consumed.
pub(crate) struct Returned<'p> {
    pub(crate) parser: Parser<'p>,
    pub(crate) own_node: OwnNode,
}

/// How many calls a hook may make to its [`ParserApi`] at one position before every call fails
/// with `HookMadeNoProgress`. Choosing among alternatives takes a few calls per position; a loop
/// that never consumes takes them all.
pub const NO_PROGRESS_BUDGET: u32 = 1024;

/// The calls a hook made at one position.
#[derive(Debug, Clone, Copy)]
struct Budget {
    /// The parser's position when the count began.
    position: usize,
    calls: u32,
}

impl<'p> ParserApi<'p> {
    /// Lend `parser` to the hook registered as `slot`. [`ParserApi::give_back`] returns it.
    pub(crate) fn new(parser: Parser<'p>, slot: &HookSlot, entry: Entry) -> Self {
        let position = parser.position();
        let (left, operand_power) = match entry {
            Entry::Start => (None, 0),
            Entry::Prefix { operand_power } => (None, operand_power),
            Entry::AfterOperand {
                left,
                operand_power,
            } => (Some(left), operand_power),
        };
        Self {
            parser,
            hook: slot.hook_type(),
            kind: slot.kind(),
            calls: Budget { position, calls: 0 },
            left,
            operand_power,
            own_node: OwnNode::Unopened,
        }
    }

    pub(crate) fn give_back(self) -> Returned<'p> {
        Returned {
            parser: self.parser,
            own_node: self.own_node,
        }
    }
}

impl ParserApi<'_> {
    /// Count one call at the current position, and fail with `HookMadeNoProgress` once the hook
    /// has used up [`NO_PROGRESS_BUDGET`] there.
    fn spend(&mut self) -> Result<(), Reported> {
        let position = self.parser.position();
        if position != self.calls.position {
            self.calls = Budget { position, calls: 0 };
        }
        self.calls.calls = self.calls.calls.saturating_add(1);
        if self.calls.calls > NO_PROGRESS_BUDGET {
            return Err(Reported::new(ParseError::hook_made_no_progress(
                self.hook.name(),
                NoProgress::LoopedInPlace,
                self.parser.next_span(),
            )));
        }
        Ok(())
    }

    /// Whether input has ended: no significant token is left.
    pub fn at_end(&mut self) -> Result<bool, Reported> {
        self.spend()?;
        Ok(self.parser.peek().is_none())
    }

    /// Whether the next token is `terminal`: a word (any case), a symbol, a literal or a token
    /// form.
    pub fn at(&mut self, terminal: &Terminal) -> Result<bool, Reported> {
        self.spend()?;
        Ok(crate::grammar::hook_at(&self.parser, terminal))
    }

    /// Whether the next token is an unquoted word this dialect does not reserve, such as `WAL`.
    pub fn at_bare_word(&mut self) -> Result<bool, Reported> {
        self.spend()?;
        Ok(crate::grammar::hook_at_bare_word(&self.parser))
    }

    /// Consume `terminal` if it is next, and say whether it was. A word becomes a `Keyword`
    /// token of the construct; a token form is wrapped in its node (`StageName`), as where a rule
    /// parses it.
    pub fn eat(&mut self, terminal: &Terminal) -> Result<bool, Reported> {
        if !self.at(terminal)? {
            return Ok(false);
        }
        match terminal {
            Terminal::Word(_) => self.parser.bump_keyword(),
            Terminal::Symbol(_) => self.parser.bump(),
            Terminal::Token(name) => match self.parser.syntax().token_form_kind(name) {
                Some(kind) => {
                    self.parser.start(kind);
                    self.parser.bump();
                    self.parser.finish();
                }
                // `at` matched, so the form exists; a bare token keeps the input lossless.
                None => self.parser.bump(),
            },
            Terminal::Literal => crate::grammar::hook_bump_literal(&mut self.parser),
        }
        Ok(true)
    }

    /// Consume `terminal`, or fail expecting it.
    pub fn expect(&mut self, terminal: &Terminal) -> Result<(), Reported> {
        if self.eat(terminal)? {
            return Ok(());
        }
        let what = match terminal {
            Terminal::Word(word) => Expectation::Word(word.clone()),
            Terminal::Symbol(symbol) => Expectation::Symbol(symbol.clone()),
            Terminal::Literal => Expectation::Literal,
            Terminal::Token(_) => Expectation::OneOf(Box::new([terminal.clone()])),
        };
        Err(self.expected(what))
    }

    /// Consume an unquoted word this dialect does not reserve, as a `Keyword` token of the
    /// construct, if one is next; say whether it was.
    pub fn eat_bare_word(&mut self) -> Result<bool, Reported> {
        if !self.at_bare_word()? {
            return Ok(false);
        }
        self.parser.bump_keyword();
        Ok(true)
    }

    /// Consume a number literal, or fail expecting [`Expectation::Number`].
    pub fn expect_number(&mut self) -> Result<(), Reported> {
        self.spend()?;
        if !crate::grammar::hook_at_number(&self.parser) {
            return Err(self.expected(Expectation::Number));
        }
        self.parser.bump();
        Ok(())
    }

    /// Consume the next token, which is not a word: punctuation, an operator or a literal keeps
    /// its kind. A word's kind is the grammar's choice (D91), so a word fails here with
    /// `WordWithoutKind`; consume it with [`bump_keyword`](Self::bump_keyword) or
    /// [`bump_name`](Self::bump_name). At the end of input this fails expecting
    /// [`Expectation::AnyToken`], so a loop that skips to a token that never comes ends.
    pub fn bump(&mut self) -> Result<(), Reported> {
        self.spend()?;
        match self.parser.peek() {
            None => Err(self.expected(Expectation::AnyToken)),
            Some(token) if is_clean_word(token) => Err(Reported::new(
                ParseError::word_without_kind(self.hook.name(), token.span),
            )),
            Some(_) => {
                self.parser.bump();
                Ok(())
            }
        }
    }

    /// Consume the next word as a `Keyword` of the construct, whether or not the dialect reserves
    /// it, or fail expecting [`Expectation::AnyWord`].
    pub fn bump_keyword(&mut self) -> Result<(), Reported> {
        self.spend()?;
        match self.parser.peek() {
            Some(token) if is_clean_word(token) => {
                self.parser.bump_keyword();
                Ok(())
            }
            _ => Err(self.expected(Expectation::AnyWord)),
        }
    }

    /// Consume the next word as a name (`Identifier`), even one the dialect reserves, or a quoted
    /// name as a `QuotedIdentifier`; otherwise fail expecting [`Expectation::AnyName`].
    pub fn bump_name(&mut self) -> Result<(), Reported> {
        self.spend()?;
        match self.parser.peek() {
            Some(token)
                if is_clean_word(token)
                    || (token.error().is_none() && token.kind() == TokenKind::QuotedIdentifier) =>
            {
                self.parser.bump_name();
                Ok(())
            }
            _ => Err(self.expected(Expectation::AnyName)),
        }
    }

    /// Parse a name, or names joined by dots (`main.user_version`), used in `position`.
    pub fn name_path(&mut self, position: NamePosition) -> Result<(), Reported> {
        self.build(|parser| crate::grammar::hook_name_path(parser, position))
    }

    /// Parse an expression: the dialect's operators and expression hooks, from the loosest level.
    pub fn expr(&mut self) -> Result<(), Reported> {
        self.build(|parser| crate::grammar::hook_operand(parser, 0))
    }

    /// Parse the operand on the right of a prefix or infix hook: an expression whose operators
    /// bind tighter than the hook's level, so `PRIOR a + b` is `(PRIOR a) + b`. A hook at any other
    /// place has no level, and this is [`expr`](Self::expr).
    pub fn operand(&mut self) -> Result<(), Reported> {
        let power = self.operand_power;
        self.build(|parser| crate::grammar::hook_operand(parser, power))
    }

    /// Parse a query: `WITH`, the dialect's query terms and its set operators, without
    /// parentheses around it.
    pub fn query(&mut self) -> Result<(), Reported> {
        self.build(crate::grammar::hook_query)
    }

    /// Parse a data type: one the dialect spells, or a type name.
    pub fn data_type(&mut self) -> Result<(), Reported> {
        self.build(crate::grammar::hook_data_type)
    }

    /// Parse one table of a `FROM` with its alias: a name, a subquery, or a table factor of the
    /// dialect. A join hook needs one on its right.
    pub fn table_reference(&mut self) -> Result<(), Reported> {
        self.build(crate::grammar::hook_table_reference)
    }

    /// Parse the clauses of the slot set this hook's type owns (`.clause::<Self>(..)`), as many as
    /// follow: each at most once and in the set's order. A clause that is repeated, out of order or
    /// malformed is reported and skipped up to the next clause, and the rest still parses. A hook
    /// that owns no slot set has no clauses.
    pub fn clauses(&mut self) -> Result<(), Reported> {
        let owner = self.hook;
        self.build(|parser| crate::grammar::hook_clauses(parser, owner))
    }

    /// Run a production of the grammar. One that fails closes the nodes it left open, so the
    /// hook's own nodes stay balanced even if the hook drops the error and goes on.
    fn build(
        &mut self,
        production: impl FnOnce(&mut Parser<'_>) -> Result<(), ParseError>,
    ) -> Result<(), Reported> {
        self.spend()?;
        let open = self.parser.open_nodes();
        production(&mut self.parser).map_err(|error| {
            self.parser.finish_down_to(open);
            Reported::new(error)
        })
    }

    /// The node kind allocated for this hook's own type when the dialect was built.
    pub fn node_self(&self) -> SyntaxKind {
        self.kind
    }

    /// The node kind allocated for another hook type, `H`, when the dialect was built. A type the
    /// dialect does not register has none: that is a `HookNodeNotRegistered` error at the next
    /// token, never a silent `Error` kind.
    pub fn node<H: SyntaxHook>(&self) -> Result<SyntaxKind, Reported> {
        self.parser
            .syntax()
            .hook_kind::<H>()
            .ok_or_else(|| self.not_registered(HookType::of::<H>().name()))
    }

    fn not_registered(&self, node: &str) -> Reported {
        Reported::new(ParseError::hook_node_not_registered(
            self.hook.name(),
            node,
            self.parser.next_span(),
        ))
    }

    /// Run `inner` inside a node of `kind`, one level deeper. The node is closed whether `inner`
    /// succeeds or fails, so a hook cannot leave one open. Each `wrap` counts towards the
    /// parser's nesting limit, like the core grammar's own nesting, so a hook that recurses
    /// through `wrap` on deeply nested input fails with `NestingTooDeep` instead of overflowing
    /// the stack.
    ///
    /// `kind` is the hook's own ([`node_self`](Self::node_self)), another hook's
    /// ([`node`](Self::node)) or a core kind the construct spells (`SyntaxKind::WhereClause`),
    /// whose shape the conformance harness checks. A number the dialect did not allocate fails with
    /// `HookNodeNotRegistered`. In an infix or postfix hook, the first node opened begins before
    /// the operand on the left and holds it.
    ///
    /// The first outermost node is the hook's one node even when `inner` fails, so a hook cannot
    /// try one shape and then wrap another. It looks ahead with [`at`](Self::at) and chooses before
    /// it opens a node.
    pub fn wrap<T>(
        &mut self,
        kind: SyntaxKind,
        inner: impl FnOnce(&mut Self) -> Result<T, Reported>,
    ) -> Result<T, Reported> {
        self.spend()?;
        if !self.parser.syntax().allocates(kind) {
            return Err(self.not_registered(&format!("{kind:?}")));
        }
        self.parser.enter_nesting().map_err(Reported::new)?;
        match self.left.take() {
            Some(left) => self.parser.open_at(left, kind),
            None => self.parser.start(kind),
        }
        let outermost = self.own_node == OwnNode::Unopened;
        let from = self.parser.position();
        if outermost {
            self.own_node = OwnNode::Open { from };
        }
        let result = inner(self);
        if outermost {
            let to = self.parser.position();
            self.own_node = OwnNode::Closed { from, to };
        }
        self.parser.finish();
        self.parser.leave_nesting();
        result
    }

    /// Build the error for `what` at the next token, and return the proof to fail with.
    pub fn expected(&mut self, what: Expectation) -> Reported {
        Reported::new(self.parser.error(what))
    }
}

/// Whether `token` is a word without a lexical error, whose kind the grammar must choose.
fn is_clean_word(token: Token<'_>) -> bool {
    token.error().is_none() && token.kind() == TokenKind::Word
}

/// A registered hook: its type, its place, and the node kind allocated for it.
#[derive(Clone)]
pub struct HookSlot {
    hook_type: HookType,
    place: HookPlace,
    hook: Arc<dyn SyntaxHook>,
    first_words: FirstWords,
    dispatch: Vec<Vec<Terminal>>,
    kind: SyntaxKind,
}

impl HookSlot {
    pub(crate) fn new<H: SyntaxHook>(hook: H, place: HookPlace) -> Self {
        let first_words = hook.first_words();
        Self {
            hook_type: HookType::of::<H>(),
            place,
            dispatch: vec![first_words.terminals()],
            first_words,
            hook: Arc::new(hook),
            kind: SyntaxKind::Error,
        }
    }

    /// The hook's type name without its path, such as `PragmaStatement`: the name of its node
    /// kind.
    pub fn name(&self) -> &'static str {
        self.hook_type.name()
    }

    pub fn hook_type(&self) -> HookType {
        self.hook_type
    }

    /// Where the engine chooses the hook.
    pub fn place(&self) -> &HookPlace {
        &self.place
    }

    pub fn hook(&self) -> &dyn SyntaxHook {
        &*self.hook
    }

    pub fn first_words(&self) -> &FirstWords {
        &self.first_words
    }

    /// The hook's first words as a dispatch key, in the form the engine chooses forms by.
    pub fn dispatch(&self) -> &[Vec<Terminal>] {
        &self.dispatch
    }

    /// The node kind allocated for the hook's type.
    pub fn kind(&self) -> SyntaxKind {
        self.kind
    }

    /// The hook as the key of a clause slot.
    pub(crate) fn clause_key(&self) -> HookClause {
        HookClause::new(self.hook_type, &self.first_words)
    }

    pub(crate) fn set_kind(&mut self, kind: SyntaxKind) {
        self.kind = kind;
    }
}

impl fmt::Debug for HookSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HookSlot")
            .field("name", &self.name())
            .field("place", &self.place)
            .field("hook", &self.hook)
            .field("kind", &self.kind)
            .finish()
    }
}

/// Two slots are equal when they are the same registration: the same type and the same value.
impl PartialEq for HookSlot {
    fn eq(&self, other: &Self) -> bool {
        self.hook_type == other.hook_type && Arc::ptr_eq(&self.hook, &other.hook)
    }
}

impl Eq for HookSlot {}
