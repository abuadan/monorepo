//! Operators and precedence as data.
//!
//! An [`OperatorTable`] is an ordered list of levels, loosest first, each with an associativity and
//! the operators that live there. A dialect inserts a level relative to an existing one and adds
//! operators to a level by name; it never writes a number. [`OperatorTable`] turns the order into
//! binding powers for a Pratt parser, so the parser reads the same table whether the operator is
//! standard or added by a dialect.

use crate::spec::{NodeRef, Primitive, Role, Rule};

/// How operators on one level group when chained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Assoc {
    /// `a - b - c` is `(a - b) - c`.
    Left,
    /// `a ^ b ^ c` is `a ^ (b ^ c)`.
    Right,
    /// Chaining is an error, as with `a < b < c` in standard SQL.
    NonAssoc,
}

/// Where an operator sits relative to its operands. This is the key the table is searched by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OpKind {
    Infix,
    Prefix,
    Postfix,
}

/// What an operator needs on its left. `OVER` applies to a call, not to any expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOperand {
    Any,
    /// A function call (`f(x)`, `count(*)`).
    Call,
}

/// What follows an infix operator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operand {
    /// An expression: `a + b`.
    Expression,
    /// A core construct that is not an expression: `x::type` takes a data type.
    Primitive(Primitive),
    /// What follows is described by a rule: `f(x) OVER (...)` takes a window.
    Rule(Box<Rule>),
    /// Two operands after the first, the second introduced by `separator`
    /// (`a BETWEEN b AND c`). The node is a ternary expression, or only when the third operand is
    /// present if `optional` (`a LIKE b [ESCAPE c]`).
    Ternary {
        /// The upper-cased words and symbols that separate the second operand from the third.
        separator: Vec<String>,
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

/// An operator form: one word or symbol, or several in order (`IS`, `DISTINCT`, `FROM`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Operator {
    pub position: Position,
    /// Upper-cased words and symbols as written.
    pub form: Vec<String>,
    /// A private node for the expression this builds; `None` uses the core binary/unary node.
    pub node: Option<NodeRef>,
    /// What the left operand must be for this operator to apply.
    pub left: LeftOperand,
}

fn owned(form: &[&str]) -> Vec<String> {
    form.iter().map(|token| (*token).to_owned()).collect()
}

impl Operator {
    fn new(position: Position, form: &[&str]) -> Self {
        Self {
            position,
            form: owned(form),
            node: None,
            left: LeftOperand::Any,
        }
    }

    pub fn infix(form: &[&str]) -> Self {
        Self::new(Position::Infix(Operand::Expression), form)
    }
    pub fn prefix(form: &[&str]) -> Self {
        Self::new(Position::Prefix, form)
    }
    pub fn postfix(form: &[&str]) -> Self {
        Self::new(Position::Postfix, form)
    }

    /// An infix operator with three operands, the third introduced by `separator`
    /// (`BETWEEN` ... `AND` ...).
    pub fn ternary(form: &[&str], separator: &[&str]) -> Self {
        Self::new(
            Position::Infix(Operand::Ternary {
                separator: owned(separator),
                optional: false,
            }),
            form,
        )
    }

    /// Like [`ternary`](Self::ternary), but the third operand may be absent (`LIKE ... ESCAPE`).
    pub fn ternary_optional(form: &[&str], separator: &[&str]) -> Self {
        Self::new(
            Position::Infix(Operand::Ternary {
                separator: owned(separator),
                optional: true,
            }),
            form,
        )
    }

    /// An infix operator whose right operand is `primitive`, not an expression (`x::type`).
    pub fn typed(form: &[&str], primitive: Primitive) -> Self {
        Self::new(Position::Infix(Operand::Primitive(primitive)), form)
    }

    /// An infix operator whose right operand is described by `rule` (`OVER` takes a window).
    pub fn with_rule(form: &[&str], rule: Rule) -> Self {
        Self::new(Position::Infix(Operand::Rule(Box::new(rule))), form)
    }

    /// Apply only when the left operand is a function call.
    pub fn after_call(mut self) -> Self {
        self.left = LeftOperand::Call;
        self
    }

    /// Build a node of a core role instead of the core expression node.
    pub fn role_node(mut self, role: Role) -> Self {
        self.node = Some(NodeRef::Role(role));
        self
    }

    /// Build a private node kind named `name` instead of the core expression node.
    pub fn node(mut self, name: &str) -> Self {
        self.node = Some(NodeRef::Private(name.to_owned()));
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
    pub name: String,
    pub assoc: Assoc,
    pub operators: Vec<Operator>,
}

impl Level {
    pub fn new(name: &str, assoc: Assoc, operators: impl IntoIterator<Item = Operator>) -> Self {
        Self {
            name: name.to_owned(),
            assoc,
            operators: operators.into_iter().collect(),
        }
    }
}

/// Where a new level goes relative to an existing one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LevelPlacement {
    /// Binds tighter than the named level, immediately after it.
    TighterThan(String),
    /// Binds looser than the named level, immediately before it.
    LooserThan(String),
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

/// The levels of standard SQL, loosest first.
///
/// The order follows common SQL practice: `NOT` binds looser than comparison (`NOT a = b` is
/// `NOT (a = b)`); `IS` predicates bind looser than comparison (`a = b IS NULL` is
/// `(a = b) IS NULL`); `BETWEEN`, `IN` and `LIKE` bind tighter than comparison but looser than
/// arithmetic (`a + 1 IN (2)` is `(a + 1) IN (2)`).
pub(crate) fn standard_levels() -> Vec<Level> {
    let infix = |forms: &[&[&str]]| {
        forms
            .iter()
            .map(|form| Operator::infix(form))
            .collect::<Vec<_>>()
    };
    vec![
        Level::new("or", Assoc::Left, [Operator::infix(&["OR"])]),
        Level::new("and", Assoc::Left, [Operator::infix(&["AND"])]),
        Level::new("not", Assoc::Right, [Operator::prefix(&["NOT"])]),
        Level::new(
            "is",
            Assoc::Left,
            infix(&[
                &["IS", "DISTINCT", "FROM"],
                &["IS", "NOT", "DISTINCT", "FROM"],
            ])
            .into_iter()
            .chain([
                Operator::postfix(&["IS", "NULL"]),
                Operator::postfix(&["IS", "NOT", "NULL"]),
            ])
            .chain(["TRUE", "FALSE", "UNKNOWN"].into_iter().flat_map(|word| {
                [
                    Operator::postfix(&["IS", word]),
                    Operator::postfix(&["IS", "NOT", word]),
                ]
            })),
        ),
        Level::new(
            "comparison",
            Assoc::NonAssoc,
            ["=", "<>", "!=", "<", "<=", ">", ">="].map(|op| Operator::infix(&[op])),
        ),
        Level::new(
            "predicate",
            Assoc::NonAssoc,
            infix(&[
                &["IN"],
                &["NOT", "IN"],
                &["SIMILAR", "TO"],
                &["NOT", "SIMILAR", "TO"],
            ])
            .into_iter()
            .chain([
                Operator::ternary_optional(&["LIKE"], &["ESCAPE"]),
                Operator::ternary_optional(&["NOT", "LIKE"], &["ESCAPE"]),
                Operator::ternary(&["BETWEEN"], &["AND"]),
                Operator::ternary(&["NOT", "BETWEEN"], &["AND"]),
            ]),
        ),
        Level::new(
            "additive",
            Assoc::Left,
            ["+", "-", "||"].map(|op| Operator::infix(&[op])),
        ),
        Level::new(
            "multiplicative",
            Assoc::Left,
            ["*", "/", "%"].map(|op| Operator::infix(&[op])),
        ),
        Level::new(
            "unary",
            Assoc::Right,
            [Operator::prefix(&["+"]), Operator::prefix(&["-"])],
        ),
        // `x::type` takes a data type; `f(x) OVER w` takes a window. Neither is an expression.
        Level::new(
            "cast",
            Assoc::Left,
            [
                Operator::typed(&["::"], Primitive::DataType),
                Operator::with_rule(&["OVER"], crate::spec::window_spec_rule())
                    .after_call()
                    .role_node(Role::WindowCall),
            ],
        ),
    ]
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

    pub(crate) fn position(&self, level: &str) -> Option<usize> {
        self.levels.iter().position(|l| l.name == level)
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
                let matches = len <= tokens.len()
                    && operator
                        .form
                        .iter()
                        .zip(tokens)
                        .all(|(form, token)| form.eq_ignore_ascii_case(token));
                if matches && best.is_none_or(|(_, _, best_len)| len > best_len) {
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

    #[test]
    fn tighter_levels_get_larger_binding_powers() {
        let table = OperatorTable::new(standard_levels());
        let power = |op: &str| table.longest_match(OpKind::Infix, &[op]).unwrap().1;
        assert!(power("OR").left < power("AND").left);
        assert!(power("AND").left < power("=").left);
        assert!(power("=").right < power("+").left);
        assert!(power("+").right < power("*").left);
    }

    #[test]
    fn associativity_shapes_the_two_sides() {
        let table = OperatorTable::new(standard_levels());
        let minus = table.longest_match(OpKind::Infix, &["-"]).unwrap().1;
        assert!(
            minus.left < minus.right,
            "left assoc: right side binds tighter"
        );
        assert!(!minus.non_associative);
        let lt = table.longest_match(OpKind::Infix, &["<"]).unwrap().1;
        assert!(lt.non_associative);
        let mut levels = standard_levels();
        levels.push(Level::new("power", Assoc::Right, [Operator::infix(&["^"])]));
        let table = OperatorTable::new(levels);
        let pow = table.longest_match(OpKind::Infix, &["^"]).unwrap().1;
        assert!(pow.left > pow.right, "right assoc: left side binds tighter");
    }

    #[test]
    fn prefix_and_postfix_bind_on_one_side_only() {
        let table = OperatorTable::new(standard_levels());
        let neg = table.longest_match(OpKind::Prefix, &["-"]).unwrap().1;
        assert_eq!((neg.left, neg.right > 0), (0, true));
        let mut levels = standard_levels();
        levels.push(Level::new(
            "factorial",
            Assoc::Left,
            [Operator::postfix(&["!"])],
        ));
        let table = OperatorTable::new(levels);
        let bang = table.longest_match(OpKind::Postfix, &["!"]).unwrap().1;
        assert_eq!((bang.right, bang.left > 0), (0, true));
        let table = OperatorTable::new(standard_levels());
        // `::` is the tightest standard infix operator.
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
        let mut levels = standard_levels();
        let comparison = levels.iter().position(|l| l.name == "comparison").unwrap();
        levels[comparison]
            .operators
            .push(Operator::infix(&["IS", "DISTINCT", "FROM"]));
        levels[comparison].operators.push(Operator::infix(&["IS"]));
        let table = OperatorTable::new(levels);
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
    levels: Vec<Vec<String>>,
}

/// Where a new set operator goes relative to one that exists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetPlacement {
    /// On the level of the named operator, binding equally (`MINUS` like `EXCEPT`).
    SameLevelAs(String),
    /// On a new level just tighter than the named operator's.
    TighterThan(String),
    /// On a new level just looser than the named operator's.
    LooserThan(String),
}

impl SetOperators {
    /// The standard set operators: `INTERSECT` binds tighter than `UNION` and `EXCEPT`.
    pub fn standard() -> Self {
        Self {
            levels: vec![
                vec!["UNION".to_owned(), "EXCEPT".to_owned()],
                vec!["INTERSECT".to_owned()],
            ],
        }
    }

    /// Every operator word, loosest level first.
    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.levels.iter().flatten().map(String::as_str)
    }

    /// The binding powers `(left, right)` of the operator written `word`, in any case.
    pub fn binding(&self, word: &str) -> Option<(u8, u8)> {
        self.levels
            .iter()
            .position(|level| level.iter().any(|w| w.eq_ignore_ascii_case(word)))
            .map(|index| {
                let left = u8::try_from(index * 2 + 1).unwrap_or(u8::MAX - 1);
                (left, left.saturating_add(1))
            })
    }

    /// Add an operator. `None` if the placement names an operator that does not exist.
    pub(crate) fn insert(&mut self, word: &str, placement: &SetPlacement) -> Option<()> {
        let word = word.to_ascii_uppercase();
        let find = |levels: &[Vec<String>], other: &str| {
            levels
                .iter()
                .position(|level| level.iter().any(|w| w.eq_ignore_ascii_case(other)))
        };
        match placement {
            SetPlacement::SameLevelAs(other) => {
                let index = find(&self.levels, other)?;
                self.levels[index].push(word);
            }
            SetPlacement::TighterThan(other) => {
                let index = find(&self.levels, other)?;
                self.levels.insert(index + 1, vec![word]);
            }
            SetPlacement::LooserThan(other) => {
                let index = find(&self.levels, other)?;
                self.levels.insert(index, vec![word]);
            }
        }
        Some(())
    }
}
