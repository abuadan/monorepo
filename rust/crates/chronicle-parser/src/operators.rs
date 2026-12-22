//! Operators and precedence as data.
//!
//! An [`OperatorTable`] is an ordered list of levels, loosest first, each with an associativity and
//! the operators that live there. A dialect inserts a level relative to an existing one and adds
//! operators to a level by name; it never writes a number. [`OperatorTable`] turns the order into
//! binding powers for a Pratt parser.

use crate::names::{Name, NodeName};
use crate::operator_form::{Form, Word};
use crate::spec::{NodeRef, Primitive};

/// How operators on one level group when chained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assoc {
    /// `a - b - c` is `(a - b) - c`.
    Left,
    /// `a ^ b ^ c` is `a ^ (b ^ c)`.
    Right,
    /// Chaining is an error, as with `a < b < c` in ANSI SQL.
    NonAssoc,
}

/// Where an operator sits relative to its operands. This is the key the table is searched by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OpKind {
    Infix,
    Prefix,
    Postfix,
}

/// What follows an infix operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    /// An expression: `a + b`.
    Expression,
    /// A core construct that is not an expression: `x::type` takes a data type.
    Primitive(Primitive),
    /// Two operands after the first, the second introduced by `separator`
    /// (`a BETWEEN b AND c`). The node is a ternary expression, or only when the third operand is
    /// present if `optional` (`a LIKE b [ESCAPE c]`).
    Ternary {
        /// What separates the second operand from the third.
        separator: Form,
        optional: bool,
    },
}

/// The place of an operator and, for an infix one, what it takes on its right. A form that does
/// not apply cannot be written: a prefix operator has no operand shape to get wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Position {
    Prefix,
    Postfix,
    Infix(Operand),
}

/// An operator: what it is written as, where it sits and what it takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operator {
    pub position: Position,
    /// What the operator is written as.
    pub form: Form,
    /// A private node for the expression this builds; `None` uses the core binary/unary node.
    pub node: Option<NodeRef>,
}

impl Operator {
    fn new(position: Position, form: impl Into<Form>) -> Self {
        Self {
            position,
            form: form.into(),
            node: None,
        }
    }

    /// `a + b`: `Operator::infix(Symbol::Plus)`, `Operator::infix(Keyword::Or)`.
    pub fn infix(form: impl Into<Form>) -> Self {
        Self::new(Position::Infix(Operand::Expression), form)
    }
    pub fn prefix(form: impl Into<Form>) -> Self {
        Self::new(Position::Prefix, form)
    }
    pub fn postfix(form: impl Into<Form>) -> Self {
        Self::new(Position::Postfix, form)
    }

    /// An infix operator with three operands, the third introduced by `separator`
    /// (`BETWEEN` ... `AND` ...).
    pub fn ternary(form: impl Into<Form>, separator: impl Into<Form>) -> Self {
        Self::new(
            Position::Infix(Operand::Ternary {
                separator: separator.into(),
                optional: false,
            }),
            form,
        )
    }

    /// Like [`ternary`](Self::ternary), but the third operand may be absent (`LIKE ... ESCAPE`).
    pub fn ternary_optional(form: impl Into<Form>, separator: impl Into<Form>) -> Self {
        Self::new(
            Position::Infix(Operand::Ternary {
                separator: separator.into(),
                optional: true,
            }),
            form,
        )
    }

    /// An infix operator whose right operand is `primitive`, not an expression (`x::type`).
    pub fn typed(form: impl Into<Form>, primitive: Primitive) -> Self {
        Self::new(Position::Infix(Operand::Primitive(primitive)), form)
    }

    /// Build a private node kind named `name` instead of the core expression node.
    pub fn node(mut self, name: NodeName) -> Self {
        self.node = Some(NodeRef::Private(name));
        self
    }

    /// Where the operator sits, as the key the table is searched by.
    pub const fn kind(&self) -> OpKind {
        match self.position {
            Position::Prefix => OpKind::Prefix,
            Position::Postfix => OpKind::Postfix,
            Position::Infix(_) => OpKind::Infix,
        }
    }
}

/// One precedence level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level {
    pub name: Name,
    pub assoc: Assoc,
    pub operators: Vec<Operator>,
}

impl Level {
    pub fn new(
        name: impl Into<Name>,
        assoc: Assoc,
        operators: impl IntoIterator<Item = Operator>,
    ) -> Self {
        Self {
            name: name.into(),
            assoc,
            operators: operators.into_iter().collect(),
        }
    }
}

/// Where a new level goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelPlacement {
    /// Binds looser than every level there is: how an empty table gets its first level.
    Loosest,
    /// Binds tighter than the named level, immediately after it.
    TighterThan(Name),
    /// Binds looser than the named level, immediately before it.
    LooserThan(Name),
}

/// How an operator found in a table binds, in the numbers a Pratt loop wants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Binding {
    /// Binding power against the operand on the left (0 for a prefix operator).
    pub left: u8,
    /// Binding power against the operand on the right (0 for a postfix operator).
    pub right: u8,
    /// A chain of this operator is an error rather than being grouped.
    pub non_associative: bool,
}

/// The compiled, ordered operator levels of a dialect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperatorTable {
    levels: Vec<Level>,
}

impl OperatorTable {
    pub(crate) fn new(levels: Vec<Level>) -> Self {
        Self { levels }
    }

    /// The levels, loosest first.
    pub fn levels(&self) -> &[Level] {
        &self.levels
    }

    /// The most tokens any operator form in this table has (at least 1).
    pub fn max_form_len(&self) -> usize {
        self.levels
            .iter()
            .flat_map(|level| &level.operators)
            .map(|operator| operator.form.len())
            .max()
            .unwrap_or(1)
    }

    pub(crate) fn levels_mut(&mut self) -> &mut Vec<Level> {
        &mut self.levels
    }

    pub(crate) fn position(&self, level: &Name) -> Option<usize> {
        self.levels.iter().position(|l| &l.name == level)
    }

    /// How an operator of `kind` on `level` binds, for a hook placed on the level. `None` if the
    /// table has no such level.
    pub(crate) fn binding_at(&self, level: &Name, kind: OpKind) -> Option<Binding> {
        let index = self.position(level)?;
        Some(binding(index, self.levels.get(index)?.assoc, kind))
    }

    /// The operator of this kind whose form is the longest prefix of `tokens` (compared ASCII
    /// case-insensitively), with its binding and how many tokens it used.
    pub fn longest_match(
        &self,
        kind: OpKind,
        tokens: &[&str],
    ) -> Option<(&Operator, Binding, usize)> {
        let mut best: Option<(&Operator, Binding, usize)> = None;
        for (index, level) in self.levels.iter().enumerate() {
            for operator in level.operators.iter().filter(|op| op.kind() == kind) {
                let len = operator.form.len();
                if operator.form.matches(tokens)
                    && best.is_none_or(|(_, _, best_len)| len > best_len)
                {
                    best = Some((operator, binding(index, level.assoc, kind), len));
                }
            }
        }
        best
    }
}

/// Levels are spaced two apart so a left-associative infix can bind slightly tighter on its right
/// and a right-associative one slightly tighter on its left. `u8` holds 127 levels, and
/// `DialectBuilder::build` rejects more.
fn binding(index: usize, assoc: Assoc, kind: OpKind) -> Binding {
    let base = u8::try_from(index * 2 + 2).unwrap_or(u8::MAX);
    match kind {
        OpKind::Prefix => Binding {
            left: 0,
            right: base,
            non_associative: false,
        },
        OpKind::Postfix => Binding {
            left: base,
            right: 0,
            non_associative: false,
        },
        OpKind::Infix => match assoc {
            Assoc::Right => Binding {
                left: base,
                right: base - 1,
                non_associative: false,
            },
            Assoc::Left | Assoc::NonAssoc => Binding {
                left: base - 1,
                right: base,
                non_associative: assoc == Assoc::NonAssoc,
            },
        },
    }
}

/// The most levels a table can have.
pub(crate) const MAX_LEVELS: usize = 120;

/// The most tokens one operator form can have.
pub const MAX_FORM_LEN: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::name;
    use crate::operator_form::Symbol;
    use crate::test_sql::{Level as TestLevel, levels};
    use chronicle_language::Keyword;

    #[test]
    fn tighter_levels_get_larger_binding_powers() {
        let table = OperatorTable::new(levels());
        let power = |op: &str| table.longest_match(OpKind::Infix, &[op]).unwrap().1;
        assert!(power("OR").left < power("AND").left);
        assert!(power("AND").left < power("=").left);
        assert!(power("=").right < power("+").left);
        assert!(power("+").right < power("*").left);
    }

    #[test]
    fn associativity_shapes_the_two_sides() {
        let table = OperatorTable::new(levels());
        let minus = table.longest_match(OpKind::Infix, &["-"]).unwrap().1;
        assert!(
            minus.left < minus.right,
            "left assoc: right side binds tighter"
        );
        assert!(!minus.non_associative);
        let lt = table.longest_match(OpKind::Infix, &["<"]).unwrap().1;
        assert!(lt.non_associative);
        let mut all = levels();
        all.push(Level::new(
            name!("power"),
            Assoc::Right,
            [Operator::infix(Symbol::Caret)],
        ));
        let table = OperatorTable::new(all);
        let pow = table.longest_match(OpKind::Infix, &["^"]).unwrap().1;
        assert!(pow.left > pow.right, "right assoc: left side binds tighter");
    }

    #[test]
    fn prefix_and_postfix_bind_on_one_side_only() {
        let table = OperatorTable::new(levels());
        let neg = table.longest_match(OpKind::Prefix, &["-"]).unwrap().1;
        assert_eq!((neg.left, neg.right > 0), (0, true));
        let mut all = levels();
        all.push(Level::new(
            name!("factorial"),
            Assoc::Left,
            [Operator::postfix(Symbol::Bang)],
        ));
        let table = OperatorTable::new(all);
        let bang = table.longest_match(OpKind::Postfix, &["!"]).unwrap().1;
        assert_eq!((bang.right, bang.left > 0), (0, true));
        let table = OperatorTable::new(levels());
        // `::` is the tightest infix operator.
        let cast = table.longest_match(OpKind::Infix, &["::"]).unwrap().1;
        let times = table.longest_match(OpKind::Infix, &["*"]).unwrap().1;
        assert!(cast.left > times.right);
        // NOT binds looser than comparison: `NOT a = b` groups as `NOT (a = b)`.
        let not = table.longest_match(OpKind::Prefix, &["not"]).unwrap().1;
        let eq = table.longest_match(OpKind::Infix, &["="]).unwrap().1;
        assert!(not.right < eq.left);
    }

    #[test]
    fn the_longest_form_wins_and_matching_ignores_case() {
        let mut all = levels();
        let comparison = all
            .iter()
            .position(|l| l.name == TestLevel::Comparison.into())
            .unwrap();
        all[comparison].operators.push(Operator::infix(Form::words([
            Keyword::Is,
            Keyword::Distinct,
            Keyword::From,
        ])));
        all[comparison].operators.push(Operator::infix(Keyword::Is));
        let table = OperatorTable::new(all);
        let (op, _, used) = table
            .longest_match(OpKind::Infix, &["is", "distinct", "from", "x"])
            .unwrap();
        assert_eq!((op.form.len(), used), (3, 3));
        let (_, _, used) = table.longest_match(OpKind::Infix, &["IS", "NULL"]).unwrap();
        assert_eq!(used, 1);
        assert!(table.longest_match(OpKind::Infix, &["??"]).is_none());
        assert!(table.longest_match(OpKind::Prefix, &["="]).is_none());
    }
}

/// The set operators of a dialect (`UNION`, `INTERSECT`, ...) and how they bind. Each level is a
/// list of words that bind equally, grouping left to right; levels run loosest first, so an
/// operator on a later level binds tighter. A dialect adds an operator with
/// [`SetPlacement`], never a number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetOperators {
    levels: Vec<Vec<Word>>,
}

/// Where a new set operator goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetPlacement {
    /// On a new level looser than every one there is: how a dialect gets its first set operator.
    Loosest,
    /// On the level of the named operator, binding equally (`MINUS` like `EXCEPT`).
    SameLevelAs(Word),
    /// On a new level just tighter than the named operator's.
    TighterThan(Word),
    /// On a new level just looser than the named operator's.
    LooserThan(Word),
}

impl SetPlacement {
    /// The operator this placement is relative to, if it is.
    pub fn anchor(&self) -> Option<&Word> {
        match self {
            Self::Loosest => None,
            Self::SameLevelAs(word) | Self::TighterThan(word) | Self::LooserThan(word) => {
                Some(word)
            }
        }
    }
}

impl SetOperators {
    /// Set operators in `levels`, loosest first.
    pub(crate) fn new(levels: Vec<Vec<Word>>) -> Self {
        Self { levels }
    }

    /// Every operator word, loosest level first.
    pub fn words(&self) -> impl Iterator<Item = &Word> {
        self.levels.iter().flatten()
    }

    /// The binding powers `(left, right)` of the operator `word`.
    pub fn binding(&self, word: &Word) -> Option<(u8, u8)> {
        self.level_of(word).map(|index| {
            let left = u8::try_from(index * 2 + 1).unwrap_or(u8::MAX - 1);
            (left, left.saturating_add(1))
        })
    }

    fn level_of(&self, word: &Word) -> Option<usize> {
        self.levels.iter().position(|level| level.contains(word))
    }

    /// Add an operator. `None` if the placement names an operator that does not exist.
    pub(crate) fn insert(&mut self, word: Word, placement: &SetPlacement) -> Option<()> {
        match placement {
            SetPlacement::Loosest => self.levels.insert(0, vec![word]),
            SetPlacement::SameLevelAs(other) => {
                let index = self.level_of(other)?;
                self.levels[index].push(word);
            }
            SetPlacement::TighterThan(other) => {
                self.levels.insert(self.level_of(other)? + 1, vec![word]);
            }
            SetPlacement::LooserThan(other) => {
                self.levels.insert(self.level_of(other)?, vec![word]);
            }
        }
        Some(())
    }
}
