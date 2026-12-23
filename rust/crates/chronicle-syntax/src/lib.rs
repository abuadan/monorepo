//! Rowan syntax-tree types shared by the Chronicle SQL frontend.
//!
//! [`SyntaxKind`] is an *open* kind: a `u16` of which the low range belongs to Chronicle's core
//! grammar and the rest is available to dialects, so a dialect can add node kinds without editing
//! this crate. Converting a raw number to a kind never fails, so a tree built by one dialect cannot
//! make another panic.
//!
//! The CamelCase constants were kept when `SyntaxKind` became a newtype, to avoid renaming about a
//! hundred call sites; dialect kinds start at `SyntaxKind::CORE_END`.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

use rowan::SyntaxKind as RowanSyntaxKind;
use std::fmt;

// Re-exported so tree builders can call `Sql::kind_to_raw`, the single place a `SyntaxKind`
// becomes a Rowan kind. `TextRange` and `TextSize` come from `chronicle-lexer`.
pub use rowan::Language;

/// What a node or token in the tree is.
///
/// Kinds below [`SyntaxKind::CORE_END`] (the count of core kinds) are Chronicle's own and are
/// available as associated constants named like enum variants (`SyntaxKind::Root`), so call sites
/// read as they did when this was an enum. Kinds at or above `CORE_END` are allocated to dialects;
/// use [`SyntaxKind::from_raw`] to make one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SyntaxKind(u16);

/// Declares each core kind once, by name. A kind's number is its position in the list, so adding a
/// kind is one line and no number is typed by hand. Numbers are not stable across edits: no tree is
/// serialised, and the dialect boundary [`SyntaxKind::CORE_END`] moves with the list.
macro_rules! core_kinds {
    ($($name:ident,)*) => {
        /// The declaration order, which supplies the numbers.
        #[derive(Clone, Copy)]
        #[repr(u16)]
        enum CoreKind {
            $($name,)*
        }

        #[allow(non_upper_case_globals, reason = "spelled like the enum variants they replace")]
        impl SyntaxKind {
            $(pub const $name: SyntaxKind = SyntaxKind(CoreKind::$name as u16);)*

            /// Every core kind, in numeric order.
            pub const CORE: &'static [SyntaxKind] = &[$(SyntaxKind::$name,)*];

            /// Core kind names, indexed by number.
            const CORE_NAMES: &'static [&'static str] = &[$(stringify!($name),)*];
        }
    };
}

core_kinds! {
    Root,
    Query,
    WithClause,
    CommonTableExpression,
    SetOperation,
    Select,
    SetOperator,
    ParenthesizedQuery,
    SelectList,
    SelectItem,
    FromClause,
    TableReference,
    TableSource,
    WindowFilterClause,
    Identifier,
    QuotedIdentifier,
    Number,
    String,
    Keyword,
    Comma,
    Dot,
    Star,
    LParen,
    RParen,
    Semicolon,
    Operator,
    Whitespace,
    LineComment,
    BlockComment,
    PrefixedWord,
    Error,
    BinaryExpression,
    PrefixExpression,
    PostfixExpression,
    ParenthesizedExpression,
    Path,
    NameRef,
    Name,
    ColumnRef,
    Alias,
    QualifiedStar,
    TernaryExpression,
    CallExpr,
    ArgList,
    DataType,
    WhereClause,
    GroupByClause,
    HavingClause,
    OrderByClause,
    LimitClause,
    SortItem,
    CastExpr,
    CaseExpr,
    WhenBranch,
    ExtractExpr,
    JoinClause,
    JoinOn,
    JoinUsing,
    CteColumnList,
    CreateStatement,
    SpecialCallExpr,
    QuantifiedExpr,
    WindowCallExpr,
    WindowSpec,
    WindowFrame,
    WindowClause,
    NamedWindow,
    InsertStatement,
    UpdateStatement,
    DeleteStatement,
    MergeStatement,
    ValuesClause,
    ValuesRow,
    SetClause,
    Assignment,
    ReturningClause,
    MergeWhen,
    ColumnDef,
    Constraint,
    AlterStatement,
    AlterAction,
    DropStatement,
    LBracket,
    RBracket,
    Parameter,
    IntervalExpr,
    TypedLiteralExpr,
    ArrayExpr,
    StructExpr,
    UescapeClause,
    SubqueryExpr,
    Wildcard,
    WildcardExcept,
    WildcardReplace,
    NullLiteral,
    TrueLiteral,
    FalseLiteral,
    BareCallExpr,
    FetchClause,
}

impl SyntaxKind {
    /// Kinds below this number are Chronicle's; dialect kinds are allocated at or above it. This is
    /// the one definition of the boundary: it is the number of core kinds, so it follows the list.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "checked by the assertion below"
    )]
    pub const CORE_END: u16 = {
        assert!(Self::CORE_NAMES.len() <= u16::MAX as usize);
        Self::CORE_NAMES.len() as u16
    };

    /// The kind with this number. Any `u16` is a valid kind, so this cannot fail.
    pub const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }

    pub const fn raw(self) -> u16 {
        self.0
    }

    /// Whether this is one of Chronicle's own kinds rather than a dialect's.
    pub const fn is_core(self) -> bool {
        self.0 < Self::CORE_END
    }
}

/// Core kinds print their name (`Root`); others print `Ext(n)`, since only the dialect that
/// allocated the number knows its name. To name any kind, dialect kinds included, use
/// `Parse::kind_name` in `chronicle-parser`.
impl fmt::Debug for SyntaxKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match Self::CORE_NAMES.get(usize::from(self.0)) {
            Some(name) => f.write_str(name),
            None => write!(f, "Ext({})", self.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sql {}

impl Language for Sql {
    type Kind = SyntaxKind;

    /// Total: every raw number is a kind.
    fn kind_from_raw(raw: RowanSyntaxKind) -> Self::Kind {
        SyntaxKind(raw.0)
    }

    fn kind_to_raw(kind: Self::Kind) -> RowanSyntaxKind {
        RowanSyntaxKind(kind.0)
    }
}

pub type SyntaxNode = rowan::SyntaxNode<Sql>;
pub type SyntaxToken = rowan::SyntaxToken<Sql>;
pub type SyntaxElement = rowan::SyntaxElement<Sql>;
pub use rowan::{
    GreenNode, GreenNodeBuilder, GreenNodeData, GreenToken, GreenTokenData, NodeOrToken, WalkEvent,
};

/// The stack one step of a recursion may use before the next [`with_room`]. The largest step
/// measured, in an unoptimised build, takes about a sixth of it.
const ROOM: usize = 100 * 1024;

/// How much stack is added at a time.
const ADDED: usize = 1024 * 1024;

/// Runs `step`, one level of a recursion as deep as the SQL nests, on more stack if little is
/// left. SQL may nest deeper than a thread's stack allows, and an overflow aborts the process, so
/// every recursion over nested SQL comes through here once per level.
#[inline]
pub fn with_room<T>(step: impl FnOnce() -> T) -> T {
    stacker::maybe_grow(ROOM, ADDED, step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_kinds_are_numbered_by_declaration_order() {
        assert_eq!(SyntaxKind::Root.raw(), 0);
        assert_eq!(format!("{:?}", SyntaxKind::Root), "Root");
        assert_eq!(
            format!("{:?}", SyntaxKind::WindowFilterClause),
            "WindowFilterClause"
        );
        // Numbers are contiguous from 0 and every core kind has a distinct name.
        let names: std::collections::BTreeSet<_> = SyntaxKind::CORE
            .iter()
            .enumerate()
            .map(|(index, kind)| {
                assert_eq!(usize::from(kind.raw()), index);
                assert!(kind.is_core());
                format!("{kind:?}")
            })
            .collect();
        assert_eq!(names.len(), SyntaxKind::CORE.len());
    }

    #[test]
    fn every_core_kind_is_below_the_boundary_and_its_name_round_trips() {
        // Names are checked through `Debug`, the public way a kind is named.
        let kind_named = |name: &str| {
            SyntaxKind::CORE
                .iter()
                .copied()
                .find(|kind| format!("{kind:?}") == name)
        };

        for &kind in SyntaxKind::CORE {
            assert!(kind.raw() < SyntaxKind::CORE_END);
            assert!(kind.is_core());
            assert_eq!(kind_named(&format!("{kind:?}")), Some(kind));
        }
        // The boundary is the first number no core kind uses.
        assert_eq!(usize::from(SyntaxKind::CORE_END), SyntaxKind::CORE.len());
        let first_dialect_kind = SyntaxKind::from_raw(SyntaxKind::CORE_END);
        assert!(!first_dialect_kind.is_core());
        assert_eq!(
            format!("{first_dialect_kind:?}"),
            format!("Ext({})", SyntaxKind::CORE_END)
        );
        assert_eq!(kind_named("NoSuchKind"), None);
    }

    #[test]
    fn converting_any_raw_kind_is_total_and_round_trips() {
        // The old enum panicked here for anything past 32.
        for raw in [0, 32, 33, 500, 1023, 1024, 2000, u16::MAX] {
            let kind = Sql::kind_from_raw(RowanSyntaxKind(raw));
            assert_eq!(kind.raw(), raw);
            assert_eq!(Sql::kind_to_raw(kind), RowanSyntaxKind(raw));
        }
    }

    #[test]
    fn non_core_kinds_are_marked_and_debug_as_ext() {
        let ext = SyntaxKind::from_raw(SyntaxKind::CORE_END);
        assert!(!ext.is_core());
        assert_eq!(format!("{ext:?}"), format!("Ext({})", SyntaxKind::CORE_END));
        assert_ne!(ext, SyntaxKind::Root);
    }

    #[test]
    fn a_dialect_kind_survives_a_round_trip_through_a_real_tree() {
        let pragma = SyntaxKind::from_raw(SyntaxKind::CORE_END + 7);
        let mut builder = GreenNodeBuilder::new();
        builder.start_node(Sql::kind_to_raw(SyntaxKind::Root));
        builder.start_node(Sql::kind_to_raw(pragma));
        builder.token(Sql::kind_to_raw(SyntaxKind::Keyword), "PRAGMA");
        builder.finish_node();
        builder.finish_node();
        let root = SyntaxNode::new_root(builder.finish());

        let node = root.first_child().unwrap();
        assert_eq!(node.kind(), pragma);
        assert_eq!(node.text().to_string(), "PRAGMA");
        assert_eq!(root.kind(), SyntaxKind::Root);
    }

    #[test]
    fn kinds_work_in_patterns_like_enum_variants() {
        let describe = |kind: SyntaxKind| match kind {
            SyntaxKind::Root => "root",
            SyntaxKind::Comma | SyntaxKind::Dot => "punctuation",
            _ => "other",
        };
        assert_eq!(describe(SyntaxKind::Root), "root");
        assert_eq!(describe(SyntaxKind::Dot), "punctuation");
        assert_eq!(describe(SyntaxKind::from_raw(4000)), "other");
    }
}
