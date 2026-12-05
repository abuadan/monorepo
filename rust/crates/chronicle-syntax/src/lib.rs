//! Rowan syntax-tree types shared by the Chronicle SQL frontend.
//!
//! [`SyntaxKind`] is an *open* kind: a `u16` of which the low range belongs to Chronicle's core
//! grammar and the rest is available to dialects, so a dialect can add node kinds without editing
//! this crate. Converting a raw number to a kind never fails, so a tree built by one dialect cannot
//! make another panic.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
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
    Query = 1,
    WithClause = 2,
    CommonTableExpression = 3,
    SetOperation = 4,
    Select = 5,
    SetOperator = 6,
    ParenthesizedQuery = 7,
    SelectList = 8,
    SelectItem = 9,
    FromClause = 10,
    TableReference = 11,
    TableSource = 12,
    WindowFilterClause = 13,
    Identifier = 14,
    QuotedIdentifier = 15,
    Number = 16,
    String = 17,
    Keyword = 18,
    Comma = 19,
    Dot = 20,
    Star = 21,
    LParen = 22,
    RParen = 23,
    Semicolon = 24,
    Operator = 25,
    Whitespace = 26,
    LineComment = 27,
    BlockComment = 28,
    Error = 29,
    BinaryExpression = 30,
    PrefixExpression = 31,
    PostfixExpression = 32,
    ParenthesizedExpression = 33,
    Path = 34,
    NameRef = 35,
    Name = 36,
    ColumnRef = 37,
    Alias = 38,
    QualifiedStar = 39,
    TernaryExpression = 40,
    CallExpr = 41,
    ArgList = 42,
    DataType = 43,
    WhereClause = 44,
    GroupByClause = 45,
    HavingClause = 46,
    OrderByClause = 47,
    LimitClause = 48,
    SortItem = 49,
    CastExpr = 50,
    CaseExpr = 51,
    WhenBranch = 52,
    ExtractExpr = 53,
    JoinClause = 54,
    JoinOn = 55,
    JoinUsing = 56,
    CteColumnList = 57,
    CreateStatement = 58,
    SpecialCallExpr = 59,
    QuantifiedExpr = 60,
    WindowCallExpr = 61,
    WindowSpec = 62,
    WindowFrame = 63,
    WindowClause = 64,
    NamedWindow = 65,
    InsertStatement = 66,
    UpdateStatement = 67,
    DeleteStatement = 68,
    MergeStatement = 69,
    ValuesClause = 70,
    ValuesRow = 71,
    SetClause = 72,
    Assignment = 73,
    ReturningClause = 74,
    MergeWhen = 75,
    ColumnDef = 76,
    Constraint = 77,
    AlterStatement = 78,
    AlterAction = 79,
    DropStatement = 80,
    LBracket = 81,
    RBracket = 82,
    Parameter = 83,
    IntervalExpr = 84,
    TypedLiteralExpr = 85,
    ArrayExpr = 86,
    StructExpr = 87,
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
        assert_eq!(SyntaxKind::Error.raw(), 29);
        assert_eq!(SyntaxKind::ParenthesizedExpression.raw(), 33);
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
        assert_eq!(SyntaxKind::CORE.len(), 88);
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
