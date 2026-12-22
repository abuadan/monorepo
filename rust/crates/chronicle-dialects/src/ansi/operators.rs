//! `ansi`'s operators: the precedence levels, and the set operators.

use chronicle_authoring::names::Name;
use chronicle_authoring::operator_form::{Form, Symbol};
use chronicle_authoring::operators::{Assoc, Level, LevelPlacement, Operator, SetPlacement};
use chronicle_authoring::spec::Primitive;
use chronicle_authoring::{DialectBuilder, Keyword, name};

/// The precedence levels of `ansi`, loosest first. A dialect that extends it places its own levels
/// and operators beside these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperatorLevel {
    Or,
    And,
    Not,
    /// `IS NULL`, `IS TRUE`, `IS DISTINCT FROM` and their negations.
    Is,
    Comparison,
    /// `IN`, `LIKE`, `BETWEEN`, `SIMILAR TO` and their negations.
    Predicate,
    /// `+`, `-` and `||`.
    Additive,
    Multiplicative,
    /// A sign before its operand.
    Unary,
    /// `x::type` and `f(x) OVER w`, the tightest.
    Cast,
}

impl std::convert::From<OperatorLevel> for Name {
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

/// Add the operator levels and the set operators.
pub(super) fn declare(builder: DialectBuilder) -> DialectBuilder {
    // Each level is placed at the loose end, so the tightest is added first.
    levels()
        .into_iter()
        .rev()
        .fold(builder, |builder, level| {
            builder.operator_level(level, LevelPlacement::Loosest)
        })
        // `INTERSECT` binds tighter than `UNION` and `EXCEPT`.
        .set_operator(Keyword::Union, SetPlacement::Loosest)
        .set_operator(
            Keyword::Except,
            SetPlacement::SameLevelAs(Keyword::Union.into()),
        )
        .set_operator(
            Keyword::Intersect,
            SetPlacement::TighterThan(Keyword::Union.into()),
        )
}

/// The levels, loosest first.
fn levels() -> Vec<Level> {
    use Keyword as K;
    use OperatorLevel as L;
    let is = |tail: &[K]| {
        let mut words = vec![K::Is];
        words.extend_from_slice(tail);
        Form::words(words)
    };
    let symbols = |symbols: &[Symbol]| {
        symbols
            .iter()
            .cloned()
            .map(Operator::infix)
            .collect::<Vec<_>>()
    };
    vec![
        Level::new(L::Or, Assoc::Left, [Operator::infix(K::Or)]),
        Level::new(L::And, Assoc::Left, [Operator::infix(K::And)]),
        Level::new(L::Not, Assoc::Right, [Operator::prefix(K::Not)]),
        Level::new(
            L::Is,
            Assoc::Left,
            [
                Operator::infix(is(&[K::Distinct, K::From])),
                Operator::infix(is(&[K::Not, K::Distinct, K::From])),
                Operator::postfix(is(&[K::Null])),
                Operator::postfix(is(&[K::Not, K::Null])),
            ]
            .into_iter()
            .chain(
                [K::True, K::False, K::Unknown]
                    .into_iter()
                    .flat_map(|word| {
                        [
                            Operator::postfix(is(&[word])),
                            Operator::postfix(is(&[K::Not, word])),
                        ]
                    }),
            ),
        ),
        Level::new(
            L::Comparison,
            Assoc::NonAssoc,
            symbols(&[
                Symbol::Eq,
                Symbol::NotEq,
                Symbol::Lt,
                Symbol::LtEq,
                Symbol::Gt,
                Symbol::GtEq,
            ]),
        ),
        Level::new(
            L::Predicate,
            Assoc::NonAssoc,
            [
                Operator::infix(K::In),
                Operator::infix(Form::words([K::Not, K::In])),
                Operator::infix(Form::words([K::Similar, K::To])),
                Operator::infix(Form::words([K::Not, K::Similar, K::To])),
                Operator::ternary_optional(K::Like, K::Escape),
                Operator::ternary_optional(Form::words([K::Not, K::Like]), K::Escape),
                Operator::ternary(K::Between, K::And),
                Operator::ternary(Form::words([K::Not, K::Between]), K::And),
            ],
        ),
        Level::new(
            L::Additive,
            Assoc::Left,
            symbols(&[Symbol::Plus, Symbol::Minus, Symbol::Concat]),
        ),
        Level::new(
            L::Multiplicative,
            Assoc::Left,
            symbols(&[Symbol::Star, Symbol::Slash, Symbol::Percent]),
        ),
        Level::new(
            L::Unary,
            Assoc::Right,
            [
                Operator::prefix(Symbol::Plus),
                Operator::prefix(Symbol::Minus),
            ],
        ),
        // `x::type` takes a data type. `f(x) OVER w` binds as tightly, and is a hook (`Over`).
        Level::new(
            L::Cast,
            Assoc::Left,
            [Operator::typed(Symbol::DoubleColon, Primitive::DataType)],
        ),
    ]
}
