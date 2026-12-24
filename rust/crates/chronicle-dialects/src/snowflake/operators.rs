//! Snowflake's operators: the precedence levels and the set operators.
//!
//! The documentation orders some of them: `NOT`, `AND`, `OR` (sql-reference/operators-logical), the
//! arithmetic ones (operators-arithmetic), and `::` above a sign (data-type-conversion, "Casting and
//! precedence"). Where `||`, the comparisons, `IS`, `IN`, `LIKE` and `BETWEEN` stand, and that a
//! comparison does not chain, is not verified: those levels are as `ansi` has them.

use chronicle_authoring::names::Name;
use chronicle_authoring::operator_form::{Form, Symbol, Word};
use chronicle_authoring::operators::{Assoc, Level, LevelPlacement, Operator, SetPlacement};
use chronicle_authoring::spec::Primitive;
use chronicle_authoring::{DialectBuilder, Keyword, name};

/// Snowflake's precedence levels, loosest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperatorLevel {
    Or,
    And,
    Not,
    /// `IS NULL`, `IS TRUE`, `IS DISTINCT FROM` and their like.
    Is,
    Comparison,
    /// `IN`, `LIKE`, `BETWEEN` and their negations.
    Predicate,
    /// `+`, `-` and `||`.
    Additive,
    Multiplicative,
    /// A sign before its operand.
    Unary,
    /// `x::type` and `f(x) OVER (...)`, the tightest.
    Cast,
}

impl From<OperatorLevel> for Name {
    fn from(level: OperatorLevel) -> Self {
        match level {
            OperatorLevel::Or => name!("or"),
            OperatorLevel::And => name!("and"),
            OperatorLevel::Not => name!("not"),
            OperatorLevel::Is => name!("is"),
            OperatorLevel::Comparison => name!("comparison"),
            OperatorLevel::Predicate => name!("predicate"),
            OperatorLevel::Additive => name!("additive"),
            OperatorLevel::Multiplicative => name!("multiplicative"),
            OperatorLevel::Unary => name!("unary"),
            OperatorLevel::Cast => name!("cast"),
        }
    }
}

/// The comparisons (sql-reference/operators-comparison), which a quantifier can follow too.
pub(super) const COMPARISONS: [Symbol; 7] = [
    Symbol::Eq,
    Symbol::NotEq,
    Symbol::BangEq,
    Symbol::Lt,
    Symbol::LtEq,
    Symbol::Gt,
    Symbol::GtEq,
];

/// Add the operator levels and the set operators (sql-reference/operators-query). Only `UNION` has a
/// quantifier. `MINUS` and `BY NAME` are not supported yet.
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    let union = || Word::from(Keyword::Union);
    // Each level is placed at the loose end, so the tightest is added first.
    let levels = levels().into_iter().rev();
    levels
        .fold(builder, |builder, level| {
            builder.operator_level(level, LevelPlacement::Loosest)
        })
        .set_operator(union(), SetPlacement::Loosest)
        .set_operator(Keyword::Except, SetPlacement::SameLevelAs(union()))
        .set_operator(Keyword::Intersect, SetPlacement::TighterThan(union()))
        .operator_quantifiers(union(), [Keyword::All, Keyword::Distinct])
        .operator_quantifiers(Keyword::Except, [Keyword::All; 0])
        .operator_quantifiers(Keyword::Intersect, [Keyword::All; 0])
}

/// The levels, loosest first.
fn levels() -> [Level; 10] {
    use Keyword as K;
    use OperatorLevel as L;
    let is = |tail: &[K]| Form::words([&[K::Is], tail].concat());
    let not = |tail: &[K]| Form::words([&[K::Not], tail].concat());
    let infix = |symbols: &[Symbol]| -> Vec<Operator> {
        symbols.iter().cloned().map(Operator::infix).collect()
    };
    [
        Level::new(L::Or, Assoc::Left, [Operator::infix(K::Or)]),
        Level::new(L::And, Assoc::Left, [Operator::infix(K::And)]),
        Level::new(L::Not, Assoc::Right, [Operator::prefix(K::Not)]),
        // No page has `IS TRUE`, `IS FALSE` or `IS UNKNOWN`, and none excludes them: not verified.
        Level::new(
            L::Is,
            Assoc::Left,
            [
                Operator::infix(is(&[K::Distinct, K::From])),
                Operator::infix(is(&[K::Not, K::Distinct, K::From])),
                Operator::postfix(is(&[K::Null])),
                Operator::postfix(is(&[K::Not, K::Null])),
                Operator::postfix(is(&[K::True])),
                Operator::postfix(is(&[K::Not, K::True])),
                Operator::postfix(is(&[K::False])),
                Operator::postfix(is(&[K::Not, K::False])),
                Operator::postfix(is(&[K::Unknown])),
                Operator::postfix(is(&[K::Not, K::Unknown])),
            ],
        ),
        Level::new(L::Comparison, Assoc::NonAssoc, infix(&COMPARISONS)),
        // `IN` is a hook (`In`), and so are `LIKE ANY` and `LIKE ALL` (`QuantifiedLike`).
        Level::new(
            L::Predicate,
            Assoc::NonAssoc,
            [
                Operator::ternary_optional(K::Like, K::Escape),
                Operator::ternary_optional(not(&[K::Like]), K::Escape),
                Operator::ternary(K::Between, K::And),
                Operator::ternary(not(&[K::Between]), K::And),
            ],
        ),
        Level::new(
            L::Additive,
            Assoc::Left,
            infix(&[Symbol::Plus, Symbol::Minus, Symbol::Concat]),
        ),
        Level::new(
            L::Multiplicative,
            Assoc::Left,
            infix(&[Symbol::Star, Symbol::Slash, Symbol::Percent]),
        ),
        Level::new(
            L::Unary,
            Assoc::Right,
            [
                Operator::prefix(Symbol::Plus),
                Operator::prefix(Symbol::Minus),
            ],
        ),
        Level::new(
            L::Cast,
            Assoc::Left,
            [Operator::typed(Symbol::DoubleColon, Primitive::DataType)],
        ),
    ]
}
