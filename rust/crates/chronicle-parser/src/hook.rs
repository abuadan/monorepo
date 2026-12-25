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
//! - **Bounded nesting.** A level is counted against the parser's nesting limit wherever a hook could
//!   come back to itself, so one that recurses through its [`ParserApi`] fails with
//!   `NestingTooDeep` instead of overflowing the stack. An expression, a query term, a data type and
//!   [`ParserApi::brackets`] always count. [`ParserApi::query`], [`ParserApi::table_reference`],
//!   [`ParserApi::table_references`], [`ParserApi::clause_of`] and [`ParserApi::clauses`] count when
//!   they go no further into a query than the hook's own place, unless the hook has already counted
//!   a level around them. [`ParserApi::wrap`] counts past the first [`UNCOUNTED_NODES`] nodes open
//!   inside one another. A hook whose own code recurses through none of them is not counted.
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
//!   their first words, and the words of statement, query term, query, clause and join hooks are
//!   themselves stops. An error inside an expression or a table factor is recovered at the item
//!   that holds it.
//!
//! # Places
//!
//! The dialect builder registers a hook at one place ([`HookPlace`]): `.statement(H)`,
//! `.clause::<Owner>(H, After(..))`, `.expression(H)`, `.prefix(level, H)`, `.infix(level, H)`,
//! `.postfix(level, H)`, `.table_factor(H)`, `.join(H)`, `.query_term(H)`, `.query(H)`. An infix or
//! postfix hook runs after its left operand is parsed; the first node it opens holds that operand.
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

use place::Depth;
pub use place::{After, Before, First, HookClause, HookPlace, HookType, SlotOwner, SlotPlace};

use crate::error::Delimiter;
use crate::expectation::Expectation;
use crate::names::Name;
use crate::operator_form::{Symbol, Word};
use crate::parser::Parser;
use crate::spec::{NamePosition, NameRole, NameShape, NameSpec, Terminal};
use crate::{NoProgress, ParseError};
use chronicle_lexer::{Token, TokenKind};
use chronicle_syntax::{SyntaxKind, with_room};
use std::fmt;
use std::sync::Arc;

/// One construct's grammar: the words it begins with, and how it parses.
///
/// A hook is a value registered with the dialect builder; its type identifies it, so a hook needs
/// no name string. Implementations hold no parse state: `parse` takes `&self`, and the same hook
/// parses every occurrence, on any thread.
pub trait SyntaxHook: Send + Sync + fmt::Debug + 'static {
    /// What the construct begins with. The engine chooses the hook when the next tokens are one of
    /// these ways to begin; where nothing else can stand, the first word of one alone also chooses
    /// it, so the hook reports what it needed next.
    fn first_words(&self) -> FirstWords;

    /// The core node kind the construct builds, if it is one Chronicle already knows (`CASE` is a
    /// `CaseExpr` in every dialect). [`ParserApi::node_self`] is then that kind, and the hook gets
    /// none of its own. By default a hook has a kind of its own.
    fn core_kind(&self) -> Option<SyntaxKind> {
        None
    }

    /// Parse the construct from its first word, all of it inside one [`ParserApi::wrap`]: a token
    /// left outside that node is an error (`HookMadeNoNode`). On failure, return the [`Reported`] the
    /// [`ParserApi`] gave for the error; the engine reports it and recovers.
    fn parse(&self, p: &mut ParserApi<'_>) -> Result<(), Reported>;
}

/// What a hook begins with: a word (`PRAGMA`), a symbol (`[`) or a prefixed word (`@stage`), and
/// the ones that must follow it. A construct that can begin in several ways (`ANY`, `ALL` or
/// `SOME`) lists each with [`or`](Self::or). There is always a way, and no way is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstWords(Vec<Vec<Terminal>>);

impl FirstWords {
    /// A construct that begins with the word `first`.
    pub fn word(first: impl Into<Word>) -> Self {
        Self(vec![vec![Terminal::Word(first.into())]])
    }

    /// A construct that begins with the symbol `first`, which the dialect's lexing reads.
    pub fn symbol(first: Symbol) -> Self {
        Self(vec![vec![Terminal::Symbol(first)]])
    }

    /// A construct that begins with a prefixed word of the token form `name` (`stage` for
    /// `@stage`), which the dialect declares.
    pub fn token_form(name: Name) -> Self {
        Self(vec![vec![Terminal::Token(name)]])
    }

    /// What comes next, in every way listed so far.
    pub fn then(mut self, next: impl Into<Terminal>) -> Self {
        let next = next.into();
        for way in &mut self.0 {
            way.push(next.clone());
        }
        self
    }

    /// Another way to begin. Where the hook is a clause, list its ways in the order they are written
    /// in: after a mistake in one, a later way (`FETCH` after `OFFSET`) is read as the rest of the
    /// same clause and not as a second one.
    pub fn or(mut self, other: Self) -> Self {
        self.0.extend(other.0);
        self
    }

    /// Every way to begin, as the terminals in order. Neither the list nor a way is ever empty.
    pub fn ways(&self) -> &[Vec<Terminal>] {
        &self.0
    }

    /// The first way as it is written in SQL, for messages.
    pub(crate) fn text(&self) -> String {
        written(self.0.first().map_or(&[], Vec::as_slice))
    }
}

/// One way to begin, as it is written in SQL.
fn written(way: &[Terminal]) -> String {
    let texts: Vec<&str> = way.iter().map(Terminal::text).collect();
    texts.join(" ")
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
    /// The kind of the node that operand is, if it is a node and not a lone token.
    left_kind: Option<SyntaxKind>,
    /// How tightly [`operand`](Self::operand) binds: 0, the loosest, for a hook with no level.
    operand_power: u8,
    /// The first outermost node the hook opened itself.
    own_node: OwnNode,
    /// How many nodes the hook has open now.
    open_nodes: usize,
    /// How far inside a query the hook's place is.
    depth: Depth,
    /// How many levels of nesting the hook has counted and not left.
    counted: usize,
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

/// A form of literal that a construct takes, or refuses, where [`Terminal::Literal`] is any.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiteralForm {
    /// Decimal digits alone: `42`.
    Integer,
    /// A number with no digit separator: `42`, `1.5`, `0x1F`.
    PlainNumber,
    /// A string with no prefix: `'x'`.
    PlainString,
    /// `?`, `:name`.
    Parameter,
}

/// How many calls a hook may make to its [`ParserApi`] at one position before every call fails
/// with `HookMadeNoProgress`. Choosing among alternatives takes a few calls per position; a loop
/// that never consumes takes them all.
pub const NO_PROGRESS_BUDGET: u32 = 1024;

/// How many nodes a hook may have open, one inside another, before they count towards the parser's
/// nesting limit. A construct's own fixed shape (`Select` holds a `SelectList` holds a `SelectItem`)
/// is not nesting: the engine counts each construct where it enters one, and only a hook that
/// recurses into itself opens more.
pub const UNCOUNTED_NODES: usize = 3;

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
            left_kind: left.and_then(|left| parser.node_kind_at(left)),
            parser,
            hook: slot.hook_type(),
            kind: slot.kind(),
            calls: Budget { position, calls: 0 },
            left,
            operand_power,
            own_node: OwnNode::Unopened,
            open_nodes: 0,
            depth: slot.place().depth(),
            counted: 0,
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

    /// Whether the token `n` places after the next one (0 is the next) is `terminal`.
    pub fn at_nth(&mut self, n: usize, terminal: &Terminal) -> Result<bool, Reported> {
        self.spend()?;
        Ok(crate::grammar::hook_at_nth(&self.parser, n, terminal))
    }

    /// Whether the token `n` places after the next one (0 is the next) can stand as a name at
    /// `position`: a word the dialect lets be a name there, or a quoted name.
    pub fn at_name_nth(&mut self, n: usize, position: NamePosition) -> Result<bool, Reported> {
        self.spend()?;
        Ok(self.parser.at_name(n, position))
    }

    /// Whether a name, or names joined by dots, that begins at `position`, and then `after` come
    /// next: `t.*` is a path and then `.` and `*`. The path may be of any length.
    pub fn at_path_then(
        &mut self,
        position: NamePosition,
        after: &[Terminal],
    ) -> Result<bool, Reported> {
        self.spend()?;
        Ok(crate::grammar::hook_at_path_then(
            &self.parser,
            position,
            after,
        ))
    }

    /// Whether the next tokens can begin an expression.
    pub fn at_expr(&mut self) -> Result<bool, Reported> {
        self.spend()?;
        Ok(crate::grammar::hook_at_expr(&self.parser))
    }

    /// Whether the next tokens can begin a data type where one is optional: a type the dialect
    /// spells, or a name that is no reserved word and may name a type.
    pub fn at_data_type(&mut self) -> Result<bool, Reported> {
        self.spend()?;
        Ok(crate::grammar::hook_at_data_type(&self.parser))
    }

    /// Whether the next tokens can begin a query, a bracket included.
    pub fn at_query(&mut self) -> Result<bool, Reported> {
        self.spend()?;
        Ok(crate::grammar::hook_at_query(&self.parser))
    }

    /// Whether the words `n` places after the next token (0 is the next) begin a query. A bracket
    /// there does not count: it begins an expression as well.
    pub fn at_query_nth(&mut self, n: usize) -> Result<bool, Reported> {
        self.spend()?;
        Ok(crate::grammar::hook_at_query_words(&self.parser, n))
    }

    /// Whether the next token is a literal of this form, where [`Terminal::Literal`] covers them all.
    pub fn at_literal(&mut self, form: LiteralForm) -> Result<bool, Reported> {
        self.spend()?;
        Ok(crate::grammar::hook_at_literal(&self.parser, form))
    }

    /// Whether the next token is an unquoted word that can be a name somewhere in this dialect, such
    /// as `WAL`.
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
            Terminal::Symbol(_) => {
                self.parser.eat_fixed();
            }
            Terminal::Token(name) => {
                crate::grammar::hook_bump_token_form(&mut self.parser, name);
            }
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

    /// Consume an unquoted word that can be a name somewhere in this dialect, as a `Keyword` token of the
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
        self.parser.eat_fixed();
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
                ParseError::word_without_kind(self.hook.name(), token.span()),
            )),
            Some(_) => {
                self.parser.eat_fixed();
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

    /// Parse a name that refers to something, used in `position`.
    pub fn name(&mut self, position: NamePosition) -> Result<(), Reported> {
        self.spec(NameShape::Single, NameRole::Use, position)
    }

    /// Parse a name, or names joined by dots (`main.user_version`), used in `position`.
    pub fn name_path(&mut self, position: NamePosition) -> Result<(), Reported> {
        self.spec(NameShape::Path, NameRole::Use, position)
    }

    /// Parse a name this construct defines, such as a column of `CREATE TABLE`.
    pub fn define_name(&mut self, position: NamePosition) -> Result<(), Reported> {
        self.spec(NameShape::Single, NameRole::Define, position)
    }

    /// Parse a name, or names joined by dots, this construct defines, such as the table `CREATE
    /// TABLE` makes.
    pub fn define_path(&mut self, position: NamePosition) -> Result<(), Reported> {
        self.spec(NameShape::Path, NameRole::Define, position)
    }

    fn spec(
        &mut self,
        shape: NameShape,
        role: NameRole,
        position: NamePosition,
    ) -> Result<(), Reported> {
        let spec = NameSpec::new(shape, role, position);
        self.build(|parser| crate::grammar::hook_name(parser, spec))
    }

    /// Parse the alias of a query's column if one follows: a name after the dialect's alias word, or
    /// a bare name that is not the start of the next clause or join. A table's the engine reads.
    pub fn alias(&mut self) -> Result<(), Reported> {
        self.build(crate::grammar::hook_alias)
    }

    /// Parse `( inner )`. A bracket that is never closed is an error that points back at the one
    /// that opened it.
    pub fn brackets(
        &mut self,
        inner: impl FnOnce(&mut Self) -> Result<(), Reported>,
    ) -> Result<(), Reported> {
        self.spend()?;
        let opened = self
            .parser
            .open_delimiter(Delimiter::Parenthesis)
            .map_err(Reported::new)?;
        let contents = self.one_level_deeper(inner).map_err(Reported::into_error);
        self.parser
            .close_delimiter(opened, contents)
            .map_err(Reported::new)
    }

    /// Parse one or more of `item`, separated by commas. An item that fails is reported and skipped
    /// up to the next comma or clause, and the ones after it still parse.
    pub fn items(
        &mut self,
        mut item: impl FnMut(&mut Self) -> Result<(), Reported>,
    ) -> Result<(), Reported> {
        loop {
            self.spend()?;
            let mark = self.parser.mark();
            if let Err(reported) = item(self) {
                crate::grammar::hook_skip_item(&mut self.parser, &mark, reported.into_error());
            }
            if !self.parser.eat_kind(SyntaxKind::Comma) {
                return Ok(());
            }
        }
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

    /// Parse the query terms and the set operators between them, without what a dialect puts
    /// around them (`WITH`, a final `ORDER BY`). The query hook builds its query with this.
    pub fn query_body(&mut self) -> Result<(), Reported> {
        self.build(crate::grammar::hook_query_body)
    }

    /// Parse a query without parentheses around it: the dialect's query hook, or the query terms
    /// alone if it has none.
    pub fn query(&mut self) -> Result<(), Reported> {
        self.enter(Depth::Query, crate::grammar::hook_query)
    }

    /// Parse a data type: one the dialect spells, or a type name.
    pub fn data_type(&mut self) -> Result<(), Reported> {
        self.build(crate::grammar::hook_data_type)
    }

    /// Parse one table of a `FROM` with its alias: a name, a subquery, or a table factor of the
    /// dialect. A join hook needs one on its right.
    pub fn table_reference(&mut self) -> Result<(), Reported> {
        self.enter(Depth::Table, crate::grammar::hook_table_reference)
    }

    /// Parse the tables and joins of a `FROM`, after its word: one table or more, separated by
    /// commas or joined. One that fails is reported and skipped up to the next.
    pub fn table_references(&mut self) -> Result<(), Reported> {
        self.enter(Depth::Table, crate::grammar::hook_table_references)
    }

    /// Parse the clause that builds a node of `kind` if one comes next, and say whether it did: a
    /// clause of another construct's slot set that can stand here too, such as `ORDER BY` after a set
    /// operation. One that fails is reported and skipped up to the next clause.
    ///
    /// The clause is whichever the dialect lists for that kind, so a dialect's own `FETCH` is found
    /// where another's was. A hook with a node kind of its own is asked for by
    /// `p.clause_of(p.node::<H>()?)`. A kind that no clause of the dialect builds is never there: the
    /// answer is `false`, as it is for a clause that does not come next, and not an error, so that one
    /// hook can serve dialects with and without the clause.
    pub fn clause_of(&mut self, kind: SyntaxKind) -> Result<bool, Reported> {
        let before = self.parser.position();
        self.enter(Depth::Clause, |parser| {
            crate::grammar::hook_clause_of(parser, kind)
        })?;
        Ok(self.parser.position() != before)
    }

    /// Fail unless the operand before this infix or postfix hook is a function call, which `OVER`
    /// needs. Ask before consuming anything.
    pub fn after_call(&mut self) -> Result<(), Reported> {
        self.spend()?;
        if self.left_kind == Some(SyntaxKind::CallExpr) {
            return Ok(());
        }
        Err(Reported::new(crate::grammar::hook_needs_call(
            &self.parser,
            self.hook,
        )))
    }

    /// Parse the clauses of the slot set this hook's type owns (`.clause::<Self>(..)`), as many as
    /// follow: each at most once and in the set's order. A clause that is repeated, out of order or
    /// malformed is reported and skipped up to the next clause, and the rest still parses. A hook
    /// that owns no slot set has no clauses.
    pub fn clauses(&mut self) -> Result<(), Reported> {
        let owner = self.hook;
        self.enter(Depth::Clause, |parser| {
            crate::grammar::hook_clauses(parser, owner)
        })
    }

    /// Run a production that begins at `target`, one level deeper if that is nesting.
    ///
    /// Every way for hooks to recurse has a step that goes no further in than the hook taking it, so
    /// counting those steps bounds the stack: `SELECT` to its clauses to a table is one level however
    /// many hooks it passes, and the subquery that table holds is the next. A hook that has counted
    /// a level of its own around the step, such as its brackets, has paid for it. An expression, a
    /// query term and a type count themselves, wherever they are.
    fn enter(
        &mut self,
        target: Depth,
        production: impl FnOnce(&mut Parser<'_>) -> Result<(), ParseError>,
    ) -> Result<(), Reported> {
        let nests = target <= self.depth && self.counted == 0;
        if !nests {
            return self.build(production);
        }
        self.one_level_deeper(|parser| parser.build(production))
    }

    /// Run `inner` one level deeper. Every way for a hook to come back to itself counts a level, so
    /// this and [`Parser::nested`] are where the stack grows.
    fn one_level_deeper<T>(
        &mut self,
        inner: impl FnOnce(&mut Self) -> Result<T, Reported>,
    ) -> Result<T, Reported> {
        self.parser.enter_nesting().map_err(Reported::new)?;
        self.counted += 1;
        let result = with_room(|| inner(self));
        self.counted -= 1;
        self.parser.leave_nesting();
        result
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

    /// The node kind of this hook: the core kind it builds, or the one allocated for its type when
    /// the dialect was built.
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

    /// Run `inner` inside a node of `kind`. The node is closed whether `inner` succeeds or fails, so
    /// a hook cannot leave one open. Past the first few, each node open inside another counts towards
    /// the parser's nesting limit ([`UNCOUNTED_NODES`]), so a hook that recurses through `wrap` on
    /// deeply nested input fails with `NestingTooDeep` instead of overflowing the stack.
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
        if self.open_nodes < UNCOUNTED_NODES {
            return self.in_node(kind, inner);
        }
        self.one_level_deeper(|parser| parser.in_node(kind, inner))
    }

    fn in_node<T>(
        &mut self,
        kind: SyntaxKind,
        inner: impl FnOnce(&mut Self) -> Result<T, Reported>,
    ) -> Result<T, Reported> {
        self.open_nodes += 1;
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
        match result {
            Ok(_) => self.parser.finish(),
            Err(_) => self.parser.finish_failed(),
        }
        self.open_nodes -= 1;
        result
    }

    /// Build the error for `what` at the next token, and return the proof to fail with.
    pub fn expected(&mut self, what: Expectation) -> Reported {
        Reported::new(self.parser.error(what))
    }

    /// Like [`expected`](Self::expected), with a sentence that says more about the construct, for a
    /// person who does not know it.
    pub fn expected_with_help(&mut self, what: Expectation, help: &'static str) -> Reported {
        Reported::new(self.parser.error_with_help(what, help))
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
    begins: Beginnings,
    kind: HookKind,
}

/// A set that holds the first terminal of each way a hook begins, and rules a hook out by one bit of the
/// next token. Tokens that no way begins with can be in it; one that a way does begin with always
/// is.
#[derive(Debug, Clone, Copy)]
struct Beginnings(u128);

impl Beginnings {
    fn of(words: &FirstWords) -> Self {
        let firsts = words.ways().iter().filter_map(|way| way.first());
        Self(firsts.fold(0, |set, first| {
            set | match first {
                Terminal::Word(word) => Self::bit(word.text()),
                Terminal::Symbol(symbol) => Self::bit(symbol.text()),
                // Told by the token's shape and not by its text.
                Terminal::Token(_) | Terminal::Literal => u128::MAX,
            }
        }))
    }

    /// The bit of a word in any case, or of a symbol: its length and first letter choose it.
    fn bit(text: &str) -> u128 {
        let first = text.as_bytes().first().map_or(0, u8::to_ascii_lowercase);
        1 << ((usize::from(first) + 11 * text.len()) % 128)
    }

    fn may_hold(self, text: &str) -> bool {
        self.0 & Self::bit(text) != 0
    }
}

/// The node kind a hook builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HookKind {
    /// One of the core's, which other hooks may build too.
    Core(SyntaxKind),
    /// One of the hook's own, allocated when the dialect is built (`Error` until then).
    Own(SyntaxKind),
}

impl HookSlot {
    pub(crate) fn new<H: SyntaxHook>(hook: H, place: HookPlace) -> Self {
        Self::of(HookType::of::<H>(), Arc::new(hook), place)
    }

    /// The slot of `hook`, whose type is `hook_type`.
    pub(crate) fn of(hook_type: HookType, hook: Arc<dyn SyntaxHook>, place: HookPlace) -> Self {
        let first_words = hook.first_words();
        Self {
            hook_type,
            place,
            begins: Beginnings::of(&first_words),
            first_words,
            kind: hook
                .core_kind()
                .map_or(HookKind::Own(SyntaxKind::Error), HookKind::Core),
            hook,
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

    /// The ways the hook begins as dispatch keys, in the form the engine chooses forms by.
    pub fn dispatch(&self) -> &[Vec<Terminal>] {
        self.first_words.ways()
    }

    /// The ways that can begin with the token `text`: all of [`dispatch`](Self::dispatch), or none
    /// if it is cheap to tell that none does.
    pub(crate) fn dispatch_at(&self, text: &str) -> &[Vec<Terminal>] {
        if self.begins.may_hold(text) {
            self.dispatch()
        } else {
            &[]
        }
    }

    /// The words the hook can begin with. A way that begins with a symbol or a token form has none.
    pub(crate) fn words(&self) -> impl Iterator<Item = &Word> {
        self.dispatch().iter().filter_map(|way| match way.first() {
            Some(Terminal::Word(word)) => Some(word),
            Some(Terminal::Symbol(_) | Terminal::Token(_) | Terminal::Literal) | None => None,
        })
    }

    /// The node kind the hook builds: a core kind, or the one allocated for its type.
    pub fn kind(&self) -> SyntaxKind {
        match self.kind {
            HookKind::Core(kind) | HookKind::Own(kind) => kind,
        }
    }

    /// The hook's kind if it was allocated for its type; `None` if the hook builds a core kind.
    pub fn own_kind(&self) -> Option<SyntaxKind> {
        match self.kind {
            HookKind::Core(_) => None,
            HookKind::Own(kind) => Some(kind),
        }
    }

    /// The hook as the key of a clause slot.
    pub(crate) fn clause_key(&self) -> HookClause {
        HookClause::new(self.hook_type, &self.first_words)
    }

    pub(crate) fn hook_kind(&self) -> HookKind {
        self.kind
    }

    pub(crate) fn set_own_kind(&mut self, kind: SyntaxKind) {
        self.kind = HookKind::Own(kind);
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
