//! Rowan syntax-tree types shared by the Chronicle SQL frontend.

// Library code must not panic on caller-controlled input (plan-implementation.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

use rowan::SyntaxKind as RowanSyntaxKind;
// Re-exported so tree builders can call `Sql::kind_to_raw`, the single place a `SyntaxKind`
// becomes a Rowan kind. `TextRange` and `TextSize` come from `chronicle-lexer`.
pub use rowan::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u16)]
pub enum SyntaxKind {
    Root,
    QueryStatement,
    WithClause,
    CommonTableExpression,
    QueryExpression,
    QueryPrimary,
    SetOperator,
    ParenthesizedQuery,
    SelectStatement,
    SelectCore,
    SelectList,
    SelectItem,
    FromClause,
    TableReference,
    StageReference,
    QualifyClause,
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
    CustomToken,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sql {}

impl Language for Sql {
    type Kind = SyntaxKind;

    fn kind_from_raw(raw: RowanSyntaxKind) -> Self::Kind {
        match raw.0 {
            0 => SyntaxKind::Root,
            1 => SyntaxKind::QueryStatement,
            2 => SyntaxKind::WithClause,
            3 => SyntaxKind::CommonTableExpression,
            4 => SyntaxKind::QueryExpression,
            5 => SyntaxKind::QueryPrimary,
            6 => SyntaxKind::SetOperator,
            7 => SyntaxKind::ParenthesizedQuery,
            8 => SyntaxKind::SelectStatement,
            9 => SyntaxKind::SelectCore,
            10 => SyntaxKind::SelectList,
            11 => SyntaxKind::SelectItem,
            12 => SyntaxKind::FromClause,
            13 => SyntaxKind::TableReference,
            14 => SyntaxKind::StageReference,
            15 => SyntaxKind::QualifyClause,
            16 => SyntaxKind::Identifier,
            17 => SyntaxKind::QuotedIdentifier,
            18 => SyntaxKind::Number,
            19 => SyntaxKind::String,
            20 => SyntaxKind::Keyword,
            21 => SyntaxKind::Comma,
            22 => SyntaxKind::Dot,
            23 => SyntaxKind::Star,
            24 => SyntaxKind::LParen,
            25 => SyntaxKind::RParen,
            26 => SyntaxKind::Semicolon,
            27 => SyntaxKind::Operator,
            28 => SyntaxKind::Whitespace,
            29 => SyntaxKind::LineComment,
            30 => SyntaxKind::BlockComment,
            31 => SyntaxKind::CustomToken,
            32 => SyntaxKind::Error,
            other => panic!("invalid SyntaxKind raw discriminant: {other}"),
        }
    }

    fn kind_to_raw(kind: Self::Kind) -> RowanSyntaxKind {
        RowanSyntaxKind(kind as u16)
    }
}

pub type SyntaxNode = rowan::SyntaxNode<Sql>;
pub type SyntaxToken = rowan::SyntaxToken<Sql>;
pub type SyntaxElement = rowan::SyntaxElement<Sql>;
pub use rowan::{GreenNode, GreenNodeBuilder};
