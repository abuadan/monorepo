//! Rowan syntax-tree types shared by the Chronicle SQL frontend.
//!
//! [`SyntaxKind`] is an *open* kind: a `u16` of which the low range belongs to Chronicle's core
//! grammar and the rest is available to dialects, so a dialect can add node kinds without editing
//! this crate. Converting a raw number to a kind never fails, so a tree built by one dialect cannot
//! make another panic.

// Library code must not panic on caller-controlled input (plan-implementation.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

use rowan::SyntaxKind as RowanSyntaxKind;
use std::fmt;

// Re-exported so tree builders can call `Sql::kind_to_raw`, the single place a `SyntaxKind`
// becomes a Rowan kind. `TextRange` and `TextSize` come from `chronicle-lexer`.
pub use rowan::Language;

/// What a node or token in the tree is.
///
/// Kinds below [`SyntaxKind::CORE_END`] are Chronicle's own and are available as associated
/// constants named like enum variants (`SyntaxKind::Root`), so call sites read as they did when this
/// was an enum. Kinds at or above `CORE_END` are allocated to dialects; use
/// [`SyntaxKind::from_raw`] to make one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SyntaxKind(u16);

/// Defines each core kind once: its constant, its number and its name cannot disagree.
macro_rules! core_kinds {
    ($($name:ident = $value:literal,)*) => {
        #[allow(non_upper_case_globals, reason = "spelled like the enum variants they replace")]
        impl SyntaxKind {
            $(pub const $name: SyntaxKind = SyntaxKind($value);)*

            /// Every core kind, in numeric order.
            pub const CORE: &'static [SyntaxKind] = &[$(SyntaxKind::$name,)*];

            fn core_name(self) -> Option<&'static str> {
                match self.0 {
                    $($value => Some(stringify!($name)),)*
                    _ => None,
                }
            }
        }
    };
}

core_kinds! {
    Root = 0,
    QueryStatement = 1,
    WithClause = 2,
    CommonTableExpression = 3,
    QueryExpression = 4,
    QueryPrimary = 5,
    SetOperator = 6,
    ParenthesizedQuery = 7,
    SelectStatement = 8,
    SelectCore = 9,
    SelectList = 10,
    SelectItem = 11,
    FromClause = 12,
    TableReference = 13,
    TableSource = 14,
    WindowFilterClause = 15,
    Identifier = 16,
    QuotedIdentifier = 17,
    Number = 18,
    String = 19,
    Keyword = 20,
    Comma = 21,
    Dot = 22,
    Star = 23,
    LParen = 24,
    RParen = 25,
    Semicolon = 26,
    Operator = 27,
    Whitespace = 28,
    LineComment = 29,
    BlockComment = 30,
    Error = 31,
    BinaryExpression = 32,
    PrefixExpression = 33,
    PostfixExpression = 34,
    ParenthesizedExpression = 35,
    Path = 36,
    NameRef = 37,
    Name = 38,
    ColumnRef = 39,
    Alias = 40,
    QualifiedStar = 41,
    TernaryExpression = 42,
    CallExpr = 43,
    ArgList = 44,
    DataType = 45,
    WhereClause = 46,
    GroupByClause = 47,
    HavingClause = 48,
    OrderByClause = 49,
    LimitClause = 50,
    SortItem = 51,
    CastExpr = 52,
    CaseExpr = 53,
    WhenBranch = 54,
    ExtractExpr = 55,
    JoinClause = 56,
    JoinOn = 57,
    JoinUsing = 58,
    CteColumnList = 59,
}

impl SyntaxKind {
    /// Kinds below this number are Chronicle's; dialect kinds are allocated at or above it.
    pub const CORE_END: u16 = 1024;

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
/// allocated the number knows its name.
impl fmt::Debug for SyntaxKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.core_name() {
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
pub use rowan::{GreenNode, GreenNodeBuilder};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_kinds_keep_their_numbers_names_and_order() {
        assert_eq!(SyntaxKind::Root.raw(), 0);
        assert_eq!(SyntaxKind::Error.raw(), 31);
        assert_eq!(SyntaxKind::ParenthesizedExpression.raw(), 35);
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
        assert_eq!(SyntaxKind::CORE.len(), 60);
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
        assert!(SyntaxKind::from_raw(100).is_core()); // unassigned but still in the core range
        assert_eq!(format!("{ext:?}"), "Ext(1024)");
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
