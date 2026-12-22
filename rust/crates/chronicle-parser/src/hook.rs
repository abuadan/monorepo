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
//!   on success and on failure.
//! - **Bounded nesting through `wrap`.** Each [`ParserApi::wrap`] counts one level against the
//!   parser's nesting limit, as the core grammar's nesting does, so a hook that recurses through
//!   `wrap` fails with `NestingTooDeep` instead of overflowing the stack. A hook that recurses
//!   without opening a node is not counted; recursion through `p.expr()`, which M20-11 adds, is
//!   M20-11's to bound.
//! - **No silent kinds.** [`ParserApi::node_self`] is the hook's own kind;
//!   [`ParserApi::node`] for a type the dialect does not register fails with
//!   `HookNodeNotRegistered`.
//! - **The grammar chooses a word's kind** (D91). A word is consumed as a keyword
//!   ([`ParserApi::bump_keyword`], or [`ParserApi::eat`] and [`ParserApi::expect`] with a word) or
//!   as a name ([`ParserApi::bump_name`]); [`ParserApi::bump`] on a word fails with
//!   `WordWithoutKind`.
//! - **Exact spans.** A failure is a typed error at the next token, with the span rules of every
//!   parse error: the token found, or zero-width after the last significant token when input
//!   ended.
//! - **Recovery.** After an error, parsing resumes at a statement start, every hook's first words
//!   included.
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

use crate::expectation::Expectation;
use crate::operator_form::Word;
use crate::parser::Parser;
use crate::spec::{NamePosition, Terminal};
use crate::{NoProgress, ParseError};
use chronicle_lexer::{Token, TokenKind};
use chronicle_syntax::SyntaxKind;
use std::any::TypeId;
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

    /// Parse the construct from its first word. On failure, return the [`Reported`] the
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
    /// The type name of the hook the parser is lent to, for errors about how it uses it.
    hook: &'static str,
    /// The node kind allocated for that hook's type.
    kind: SyntaxKind,
    /// Calls made since the parser last consumed a token.
    calls: Budget,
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
    /// Lend `parser` to the hook registered as `slot`. [`ParserApi::into_parser`] gives it back.
    pub(crate) fn new(parser: Parser<'p>, slot: &HookSlot) -> Self {
        let position = parser.position();
        Self {
            parser,
            hook: slot.name(),
            kind: slot.kind(),
            calls: Budget { position, calls: 0 },
        }
    }

    pub(crate) fn into_parser(self) -> Parser<'p> {
        self.parser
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
                self.hook,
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
                ParseError::word_without_kind(self.hook, token.span),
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
        self.spend()?;
        crate::grammar::hook_name_path(&mut self.parser, position).map_err(Reported::new)
    }

    /// The node kind allocated for this hook's own type when the dialect was built.
    pub fn node_self(&self) -> SyntaxKind {
        self.kind
    }

    /// The node kind allocated for another hook type, `H`, when the dialect was built. A type the
    /// dialect does not register has none: that is a `HookNodeNotRegistered` error at the next
    /// token, never a silent `Error` kind.
    pub fn node<H: SyntaxHook>(&self) -> Result<SyntaxKind, Reported> {
        self.parser.syntax().hook_kind::<H>().ok_or_else(|| {
            Reported::new(ParseError::hook_node_not_registered(
                self.hook,
                short_type_name(std::any::type_name::<H>()),
                self.parser.next_span(),
            ))
        })
    }

    /// Run `inner` inside a node of `kind`, one level deeper. The node is closed whether `inner`
    /// succeeds or fails, so a hook cannot leave one open. Each `wrap` counts towards the
    /// parser's nesting limit, like the core grammar's own nesting, so a hook that recurses
    /// through `wrap` on deeply nested input fails with `NestingTooDeep` instead of overflowing
    /// the stack.
    pub fn wrap<T>(
        &mut self,
        kind: SyntaxKind,
        inner: impl FnOnce(&mut Self) -> Result<T, Reported>,
    ) -> Result<T, Reported> {
        self.spend()?;
        self.parser.enter_nesting().map_err(Reported::new)?;
        self.parser.start(kind);
        let result = inner(self);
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

/// A registered hook: its type, the name shown for it, and the node kind allocated for it.
#[derive(Clone)]
pub struct HookSlot {
    type_id: TypeId,
    name: &'static str,
    hook: Arc<dyn SyntaxHook>,
    first_words: FirstWords,
    dispatch: Vec<Vec<Terminal>>,
    kind: SyntaxKind,
}

impl HookSlot {
    pub(crate) fn new<H: SyntaxHook>(hook: H) -> Self {
        let first_words = hook.first_words();
        Self {
            type_id: TypeId::of::<H>(),
            name: short_type_name(std::any::type_name::<H>()),
            dispatch: vec![first_words.terminals()],
            first_words,
            hook: Arc::new(hook),
            kind: SyntaxKind::Error,
        }
    }

    /// The hook's type name without its path, such as `PragmaStatement`: the name of its node
    /// kind.
    pub fn name(&self) -> &'static str {
        self.name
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

    pub(crate) fn type_id(&self) -> TypeId {
        self.type_id
    }

    pub(crate) fn set_kind(&mut self, kind: SyntaxKind) {
        self.kind = kind;
    }
}

impl fmt::Debug for HookSlot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HookSlot")
            .field("name", &self.name)
            .field("hook", &self.hook)
            .field("kind", &self.kind)
            .finish()
    }
}

/// Two slots are equal when they are the same registration: the same type and the same value.
impl PartialEq for HookSlot {
    fn eq(&self, other: &Self) -> bool {
        self.type_id == other.type_id && Arc::ptr_eq(&self.hook, &other.hook)
    }
}

impl Eq for HookSlot {}

/// `a::b::PragmaStatement` → `PragmaStatement`; generic arguments are dropped.
fn short_type_name(full: &'static str) -> &'static str {
    let path = full.split('<').next().unwrap_or(full);
    path.rsplit("::").next().unwrap_or(path)
}
