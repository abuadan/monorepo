//! Where a hook is registered: the places a dialect extends (D90), and the slot sets that order the
//! clauses of a construct.
//!
//! A slot set belongs to the hook type that owns it, and a clause names its neighbour by hook, so
//! nothing here is linked by a name string:
//!
//! ```text
//! .clause::<ansi::Select>(Qualify, After(ansi::Having))
//! .clause::<Export>(Target, First)
//! .clause::<Export>(Format, After(Target))
//! ```

use super::{FirstWords, SyntaxHook, written};
use crate::names::{ClauseKey, Name};
use crate::spec::Terminal;
use std::any::TypeId;
use std::fmt;
use std::hash::{Hash, Hasher};

/// A Rust type that identifies a hook or the owner of a slot set, with its name for messages. Two
/// are equal when the types are.
#[derive(Clone, Copy)]
pub struct HookType {
    id: TypeId,
    name: &'static str,
    path: &'static str,
}

impl HookType {
    pub(crate) fn of<T: 'static>() -> Self {
        Self {
            id: TypeId::of::<T>(),
            name: short_type_name(std::any::type_name::<T>()),
            path: std::any::type_name::<T>(),
        }
    }

    /// The type's name without its path, such as `PragmaStatement`.
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// The type's name with its path, which tells `ansi`'s `Fetch` from another dialect's.
    pub(crate) fn path(&self) -> &'static str {
        self.path
    }
}

impl PartialEq for HookType {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for HookType {}

impl Hash for HookType {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl fmt::Debug for HookType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "HookType({})", self.name)
    }
}

/// `a::b::PragmaStatement` → `PragmaStatement`; generic arguments are dropped.
fn short_type_name(full: &'static str) -> &'static str {
    let path = full.split('<').next().unwrap_or(full);
    path.rsplit("::").next().unwrap_or(path)
}

/// A clause parsed by a hook, as the key of its slot. The hook's type identifies it; a message
/// shows the words it begins with, which are the SQL a person wrote.
#[derive(Debug, Clone)]
pub struct HookClause {
    hook: HookType,
    words: Box<str>,
}

impl HookClause {
    pub(crate) fn new(hook: HookType, first_words: &FirstWords) -> Self {
        Self {
            hook,
            words: first_words.text().into(),
        }
    }

    /// The same clause, shown by the words `way` of it, one of its hook's ways to begin.
    pub(crate) fn begun_by(&self, way: &[Terminal]) -> Self {
        Self {
            hook: self.hook,
            words: written(way).into(),
        }
    }

    /// The type of the hook that parses the clause.
    pub fn hook(&self) -> HookType {
        self.hook
    }

    /// The words the clause begins with, such as `GROUP BY`.
    pub fn words(&self) -> &str {
        &self.words
    }
}

impl PartialEq for HookClause {
    fn eq(&self, other: &Self) -> bool {
        self.hook == other.hook
    }
}

impl Eq for HookClause {}

impl Hash for HookClause {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hook.hash(state);
    }
}

/// A type that owns a slot set: the clauses its construct may have, in order, each at most once.
/// Every hook can own one and parses it with [`ParserApi::clauses`](super::ParserApi::clauses).
pub trait SlotOwner: 'static {}

impl<H: SyntaxHook> SlotOwner for H {}

/// Directly after a clause of the same slot set: a hook (`After(ansi::Having)`), or the name of a clause a
/// rule describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct After<C>(pub C);

/// Directly before a clause of the same slot set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Before<C>(pub C);

/// Before every clause the slot set has so far: how an empty set gets its first clause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct First;

/// Where a clause goes in its slot set: made from [`First`], [`After`] or [`Before`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotPlace {
    First,
    After(ClauseKey),
    Before(ClauseKey),
}

impl From<First> for SlotPlace {
    fn from(First: First) -> Self {
        Self::First
    }
}

impl<C: Into<ClauseKey>> From<After<C>> for SlotPlace {
    fn from(After(clause): After<C>) -> Self {
        Self::After(clause.into())
    }
}

impl<C: Into<ClauseKey>> From<Before<C>> for SlotPlace {
    fn from(Before(clause): Before<C>) -> Self {
        Self::Before(clause.into())
    }
}

/// A hook of the same slot set, as an anchor: only its type is read, and its words for messages.
impl<H: SyntaxHook> From<H> for ClauseKey {
    fn from(hook: H) -> Self {
        Self::Hook(HookClause::new(HookType::of::<H>(), &hook.first_words()))
    }
}

/// A place in the grammar where the engine chooses a hook by its first words (D90).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookPlace {
    /// A whole statement.
    Statement,
    /// A clause of the slot set `owner` owns.
    Clause { owner: HookType, at: SlotPlace },
    /// An expression that stands by itself: `TRY_CAST(x AS int)`.
    Expression,
    /// An expression form that takes the operand on its right, which binds as this level does.
    Prefix(Name),
    /// A form after an operand, with more operands of its own, that binds as this level does.
    Infix(Name),
    /// A form after an operand that ends it, and binds as this level does.
    Postfix(Name),
    /// A table in `FROM`; the engine reads the alias after it.
    TableFactor,
    /// A join in `FROM`.
    Join,
    /// What can stand where a `SELECT` does: an operand of `UNION`, a subquery, a query statement.
    QueryTerm,
    /// The whole query: what stands before and after the query terms. A dialect has one at most.
    Query,
}

/// How far inside a query a place is, outermost first. A hook that parses something further in than
/// itself cannot come back to itself that way, so only a step that goes no further in is nesting
/// (`ParserApi::enter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Depth {
    Statement,
    Query,
    QueryTerm,
    Clause,
    Table,
    Operand,
}

impl HookPlace {
    pub(crate) fn depth(&self) -> Depth {
        match self {
            Self::Statement => Depth::Statement,
            Self::Query => Depth::Query,
            Self::QueryTerm => Depth::QueryTerm,
            Self::Clause { .. } => Depth::Clause,
            Self::TableFactor | Self::Join => Depth::Table,
            Self::Expression | Self::Prefix(_) | Self::Infix(_) | Self::Postfix(_) => {
                Depth::Operand
            }
        }
    }
}
