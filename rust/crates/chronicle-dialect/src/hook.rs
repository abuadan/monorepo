//! Syntax hooks: the grammar a dialect adds, as typed Rust code (D73).
//!
//! A hook is one construct: the words it begins with ([`SyntaxHook::first_words`]), which the
//! engine dispatches on, and the code that parses it ([`SyntaxHook::parse`]) through a
//! [`ParserApi`]. Nothing links a hook by a name string: the dialect builder registers the hook's
//! value (`.statement(PragmaStatement)`), and the node kind the hook builds comes from its type
//! (`p.node::<PragmaStatement>()`), allocated when the dialect is built.
//!
//! The same type later lowers its own node (`LowerHook`, D21): lowering is a separate trait
//! registered on the same type, so adding it changes nothing here.
//!
//! The engine gives the same guarantees for hooks as for its own grammar:
//!
//! - **Progress.** A hook chosen by its first words that consumes nothing is reported
//!   (`HookMadeNoProgress`) and skipped, so a broken hook cannot stall the parse.
//! - **Balanced events.** Nodes are opened only by [`ParserApi::wrap`], which closes what it opens
//!   on success and on failure.
//! - **Exact spans.** A failure is an [`Expectation`] at the next token, with the span rules of
//!   every parse error: the token found, or zero-width after the last significant token when
//!   input ended.
//! - **Recovery.** After an error, parsing resumes at a statement start, every hook's first words
//!   included.
//!
//! `ParserApi` lives here rather than in the parser because the parser depends on this crate; the
//! parser implements the [`HookEngine`] behind it, as it does for parser extensions.
//!
//! ```
//! use chronicle_dialect::hook::{FirstWords, ParserApi, Reported, SyntaxHook};
//! use chronicle_dialect::operator_form::Word;
//! use chronicle_dialect::spec::{NamePosition, Terminal};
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
//!         p.wrap(p.node::<Self>(), |p| {
//!             p.expect(&Terminal::Word(Word::other("VACUUM")))?;
//!             if p.at_bare_word() {
//!                 p.name_path(NamePosition::Schema)?;
//!             }
//!             Ok(())
//!         })
//!     }
//! }
//! ```

use crate::Dialect;
use crate::expectation::Expectation;
use crate::operator_form::Word;
use crate::spec::{NamePosition, Terminal};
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

/// Proof that a hook's error was recorded with the parser. Only a [`ParserApi`] makes one, so a
/// hook cannot fail without saying what it expected; return it to fail with that error.
#[must_use = "return it from the hook to fail with the error it records"]
#[derive(Debug, PartialEq, Eq)]
pub struct Reported(ErrorId);

/// Which error an engine recorded. Opaque to hooks; the engine numbers its own errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorId(pub usize);

/// The parser behind a [`ParserApi`]: what an engine provides so hooks can parse. Implemented by
/// the parser; a dialect writes hooks against `ParserApi`, never against this trait.
///
/// Errors are recorded by the engine and named by an [`ErrorId`]; the engine returns the one a
/// hook fails with from [`run`].
pub trait HookEngine {
    /// Whether the next token is `terminal`.
    fn at(&self, terminal: &Terminal) -> bool;

    /// Whether the next token is an unquoted word this dialect does not reserve.
    fn at_bare_word(&self) -> bool;

    /// Whether the next token is a clean number literal.
    fn at_number(&self) -> bool;

    /// Consume the next token as the parser classifies it. Nothing happens at the end of input.
    fn bump(&mut self);

    /// Consume the next token as a keyword of the construct. Nothing happens at the end of input.
    fn bump_keyword(&mut self);

    /// Consume the next token as a literal, with the `UESCAPE` clause that may follow a `U&`
    /// string. Nothing happens at the end of input.
    fn bump_literal(&mut self);

    /// Parse a name, or names joined by dots, used in `position`.
    fn name_path(&mut self, position: NamePosition) -> Result<(), ErrorId>;

    /// Open a node of `kind`. Every `start` is followed by one `finish`.
    fn start(&mut self, kind: SyntaxKind);

    /// Close the node opened last.
    fn finish(&mut self);

    /// Record that `what` was expected at the next token.
    fn expected(&mut self, what: Expectation) -> ErrorId;
}

/// What a hook can see and do while it parses: peek and consume tokens, parse the grammar's
/// building blocks, open nodes, and fail with an [`Expectation`].
pub struct ParserApi<'p> {
    engine: &'p mut dyn HookEngine,
    dialect: &'p Dialect,
}

impl ParserApi<'_> {
    /// Whether the next token is `terminal`: a word (any case), a symbol, a literal or a token
    /// form.
    pub fn at(&self, terminal: &Terminal) -> bool {
        self.engine.at(terminal)
    }

    /// Whether the next token is an unquoted word this dialect does not reserve, such as `WAL`.
    pub fn at_bare_word(&self) -> bool {
        self.engine.at_bare_word()
    }

    /// Consume `terminal` if it is next, and say whether it was. A word becomes a `Keyword`
    /// token of the construct; a token form is wrapped in its node (`StageName`), as where a rule
    /// parses it.
    pub fn eat(&mut self, terminal: &Terminal) -> bool {
        if !self.engine.at(terminal) {
            return false;
        }
        match terminal {
            Terminal::Word(_) => self.engine.bump_keyword(),
            Terminal::Symbol(_) => self.engine.bump(),
            Terminal::Token(name) => match self.dialect.token_form_kind(name) {
                Some(kind) => {
                    self.engine.start(kind);
                    self.engine.bump();
                    self.engine.finish();
                }
                // `at` matched, so the form exists; a bare token keeps the input lossless.
                None => self.engine.bump(),
            },
            Terminal::Literal => self.engine.bump_literal(),
        }
        true
    }

    /// Consume `terminal`, or fail expecting it.
    pub fn expect(&mut self, terminal: &Terminal) -> Result<(), Reported> {
        if self.eat(terminal) {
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
    pub fn eat_bare_word(&mut self) -> bool {
        if !self.engine.at_bare_word() {
            return false;
        }
        self.engine.bump_keyword();
        true
    }

    /// Consume a number literal, or fail expecting [`Expectation::Number`].
    pub fn expect_number(&mut self) -> Result<(), Reported> {
        if !self.engine.at_number() {
            return Err(self.expected(Expectation::Number));
        }
        self.engine.bump();
        Ok(())
    }

    /// Consume the next token as the parser classifies it (an operator stays an operator).
    pub fn bump(&mut self) {
        self.engine.bump();
    }

    /// Parse a name, or names joined by dots (`main.user_version`), used in `position`.
    pub fn name_path(&mut self, position: NamePosition) -> Result<(), Reported> {
        self.engine.name_path(position).map_err(Reported)
    }

    /// The node kind allocated for hook type `H` when the dialect was built. A type this dialect
    /// does not register has none, and gets `SyntaxKind::Error`.
    pub fn node<H: SyntaxHook>(&self) -> SyntaxKind {
        self.dialect.hook_kind::<H>().unwrap_or(SyntaxKind::Error)
    }

    /// Run `inner` inside a node of `kind`. The node is closed whether `inner` succeeds or fails,
    /// so a hook cannot leave one open.
    pub fn wrap<T>(
        &mut self,
        kind: SyntaxKind,
        inner: impl FnOnce(&mut Self) -> Result<T, Reported>,
    ) -> Result<T, Reported> {
        self.engine.start(kind);
        let result = inner(self);
        self.engine.finish();
        result
    }

    /// Record that `what` was expected at the next token, and return the proof to fail with.
    pub fn expected(&mut self, what: Expectation) -> Reported {
        Reported(self.engine.expected(what))
    }
}

/// Run `hook` against `engine`. On failure, the error the hook failed with. For the parser.
pub fn run(
    hook: &dyn SyntaxHook,
    engine: &mut dyn HookEngine,
    dialect: &Dialect,
) -> Result<(), ErrorId> {
    let mut api = ParserApi { engine, dialect };
    hook.parse(&mut api).map_err(|Reported(id)| id)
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
