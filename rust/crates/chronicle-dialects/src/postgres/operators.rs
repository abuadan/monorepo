//! Postgres's operators: the precedence of `gram.y` (its `%left`, `%nonassoc` and `%right` lines), and
//! the set operators.

use chronicle_authoring::names::Name;
use chronicle_authoring::operator_form::{Form, Symbol, Word};
use chronicle_authoring::operators::{Assoc, Level, LevelPlacement, Operator, SetPlacement};
use chronicle_authoring::spec::Primitive;
use chronicle_authoring::{DialectBuilder, Keyword, name};

/// Postgres's precedence levels, loosest first.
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
    /// `||`, `->` and every operator that has no level of its own.
    Other,
    Additive,
    Multiplicative,
    /// A sign before its operand.
    Unary,
    /// `x::type` and `f(x) OVER w`, the tightest.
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
            OperatorLevel::Other => name!("other"),
            OperatorLevel::Additive => name!("additive"),
            OperatorLevel::Multiplicative => name!("multiplicative"),
            OperatorLevel::Unary => name!("unary"),
            OperatorLevel::Cast => name!("cast"),
        }
    }
}

/// The comparisons, which a quantifier can follow too (`= ANY (...)`).
pub(super) const COMPARISONS: [Symbol; 7] = [
    Symbol::Eq,
    Symbol::NotEq,
    Symbol::BangEq,
    Symbol::Lt,
    Symbol::LtEq,
    Symbol::Gt,
    Symbol::GtEq,
];

/// Add the operator levels and the set operators.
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
}

/// The levels, loosest first.
fn levels() -> [Level; 11] {
    use Keyword as K;
    use OperatorLevel as L;
    let is = |tail: &[K]| Form::words([&[K::Is], tail].concat());
    let not = |tail: &[K]| Form::words([&[K::Not], tail].concat());
    let infix = |symbols: &[Symbol]| -> Vec<Operator> {
        symbols.iter().cloned().map(Operator::infix).collect()
    };
    let mut tests = vec![
        Operator::infix(is(&[K::Distinct, K::From])),
        Operator::infix(is(&[K::Not, K::Distinct, K::From])),
    ];
    for word in [K::Null, K::True, K::False, K::Unknown] {
        tests.push(Operator::postfix(is(&[word])));
        tests.push(Operator::postfix(is(&[K::Not, word])));
    }
    [
        Level::new(L::Or, Assoc::Left, [Operator::infix(K::Or)]),
        Level::new(L::And, Assoc::Left, [Operator::infix(K::And)]),
        Level::new(L::Not, Assoc::Right, [Operator::prefix(K::Not)]),
        Level::new(L::Is, Assoc::NonAssoc, tests),
        Level::new(L::Comparison, Assoc::NonAssoc, infix(&COMPARISONS)),
        // `IN` is a hook (`In`), and so is each of these with a quantifier.
        Level::new(
            L::Predicate,
            Assoc::NonAssoc,
            [
                Operator::ternary_optional(K::Like, K::Escape),
                Operator::ternary_optional(not(&[K::Like]), K::Escape),
                Operator::ternary_optional(Form::words([K::Similar, K::To]), K::Escape),
                Operator::ternary_optional(not(&[K::Similar, K::To]), K::Escape),
                Operator::ternary(K::Between, K::And),
                Operator::ternary(not(&[K::Between]), K::And),
            ],
        ),
        Level::new(
            L::Other,
            Assoc::Left,
            infix(&[Symbol::Concat, Symbol::Arrow]),
        ),
        Level::new(
            L::Additive,
            Assoc::Left,
            infix(&[Symbol::Plus, Symbol::Minus]),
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
