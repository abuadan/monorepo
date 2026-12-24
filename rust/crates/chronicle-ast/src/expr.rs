//! Expressions.

use crate::{Ident, Loc, NotChecked, ObjectName, Query, SetQuantifier, Wildcard, WindowSpec, Word};

/// An expression. Two expressions are equal when they are written the same way, whatever their
/// spacing, comments and redundant parentheses (D24, written equality): lowering drops parentheses
/// that do not change how the expression reads, so `(a + b)` and `((a) + b)` are both `a + b`,
/// while `a * (b + c)` keeps its grouping in its structure. Whether two spellings mean the same
/// is the semantic model's question.
#[derive(Eq)]
pub struct Expr {
    /// What kind of expression it is, with its parts.
    pub kind: ExprKind,
    /// The expression without the redundant parentheses around it.
    pub loc: Loc,
}

/// The kinds of [`Expr`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExprKind {
    /// A column, `a` or `t.a`. A word the dialect declares a literal word (`NULL`, `TRUE`,
    /// `CURRENT_DATE`) is no column unless it is quoted or part of a longer name.
    Column(ObjectName),
    /// A number, a string or a parameter.
    Literal(Literal),
    /// The null value, `NULL`.
    Null,
    /// A truth value, `TRUE` or `FALSE`.
    Boolean(bool),
    /// A function called without brackets, `CURRENT_DATE`. That the word calls a function is a fact
    /// about how the dialect is parsed; the function itself is not looked up here.
    BareCall {
        /// The function's name.
        function: Word,
    },
    /// Operands joined by infix operators. A chain of same-level, left-associative operators
    /// (`a + b - c`) is one flat value, so its depth does not grow with its length.
    Binary(Chain<Expr, BinaryOp>),
    /// A prefix or postfix operator.
    Unary {
        /// The operator.
        op: UnaryOp,
        /// What it applies to.
        operand: Box<Expr>,
    },
    /// `x IS [NOT] NULL`, `x IS [NOT] TRUE` and the like.
    Is {
        /// The value tested.
        operand: Box<Expr>,
        /// Whether `NOT` is written.
        negated: bool,
        /// What it is tested for.
        test: IsTest,
    },
    /// `x [NOT] IN set`.
    In {
        /// The value looked for.
        operand: Box<Expr>,
        /// Whether `NOT` is written.
        negated: bool,
        /// Where it is looked for.
        set: InSet,
    },
    /// `x [NOT] BETWEEN low AND high`.
    Between {
        /// The value tested.
        operand: Box<Expr>,
        /// Whether `NOT` is written.
        negated: bool,
        /// The lower bound.
        low: Box<Expr>,
        /// The upper bound.
        high: Box<Expr>,
    },
    /// `x [NOT] LIKE pattern [ESCAPE escape]`.
    Like {
        /// The value matched.
        operand: Box<Expr>,
        /// Whether `NOT` is written.
        negated: bool,
        /// The pattern.
        pattern: Box<Expr>,
        /// The escape character.
        escape: Option<Box<Expr>>,
    },
    /// A function call, `f(a, b)`.
    Call(Call),
    /// A function called over a window, `f(x) OVER (...)`.
    WindowCall {
        /// The function.
        call: Call,
        /// The window.
        over: Over,
    },
    /// A standard function whose arguments are separated by keywords, such as
    /// `TRIM(LEADING 'x' FROM a)`.
    KeywordCall {
        /// The function's name.
        function: Word,
        /// What stands in its brackets, in order, commas left out.
        parts: Vec<CallPart>,
    },
    /// A cast, as written.
    Cast {
        /// The value cast.
        operand: Box<Expr>,
        /// The type it is cast to.
        data_type: TypeName,
        /// How the cast is spelled.
        style: CastStyle,
    },
    /// `CASE ... END`.
    Case {
        /// The value a simple `CASE` compares.
        operand: Option<Box<Expr>>,
        /// The `WHEN` branches, in order.
        branches: Vec<WhenBranch>,
        /// The result after `ELSE`.
        otherwise: Option<Box<Expr>>,
    },
    /// `EXTRACT(field FROM source)`.
    Extract {
        /// The field, such as `year`.
        field: Ident,
        /// What it is taken from.
        source: Box<Expr>,
    },
    /// `ANY (...)`, `ALL (...)` or `SOME (...)`, beside a comparison.
    Quantified {
        /// Which of the three.
        quantifier: Quantifier,
        /// The subquery ([`ExprKind::Subquery`]) or the array.
        operand: Box<Expr>,
    },
    /// `EXISTS (query)`.
    Exists(Box<Query>),
    /// A subquery used as a value.
    Subquery(Box<Query>),
    /// `INTERVAL '1' DAY`.
    Interval {
        /// The value.
        value: Literal,
        /// The unit; `None` when the value states it itself, as in `INTERVAL '1 day'`.
        unit: Option<IntervalUnit>,
    },
    /// `DATE '2024-01-01'`.
    TypedLiteral {
        /// The type.
        type_name: Word,
        /// The value.
        value: Literal,
    },
    /// `ARRAY[a, b]`.
    Array(Vec<Expr>),
    /// `STRUCT(1 AS a, 2)`.
    Struct(Vec<StructField>),
    /// A row of several values, `(a, b)`.
    Row(Vec<Expr>),
    /// An expression of a shape not lowered yet, or one the dialect added.
    NotChecked(NotChecked),
}

/// The unit of an [`ExprKind::Interval`]. Which words are units is the dialect's to say.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IntervalUnit {
    /// One field, such as `DAY`.
    Single(Word),
    /// The fields from one to another, such as `DAY TO SECOND`.
    Range {
        /// The first field.
        from: Word,
        /// The last field.
        to: Word,
    },
}

/// A literal, kept as written. It can hold customer data, so no message may show it
/// (conventions.md R10).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Literal {
    /// What kind of token it is.
    pub kind: LiteralKind,
    /// The token's text, quotes and prefix included.
    pub written: String,
    /// The string after `UESCAPE`, as written.
    pub uescape: Option<String>,
}

/// The kinds of [`Literal`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LiteralKind {
    /// A number.
    Number,
    /// A string.
    String,
    /// A parameter, such as `$1`.
    Parameter,
}

/// Operands joined by operators, in source order: `first op operand op operand ...`. It always
/// holds at least two operands.
#[derive(Eq)]
pub struct Chain<T, Op> {
    pub(crate) first: Box<T>,
    pub(crate) links: Vec<Link<T, Op>>,
}

/// An operator of a [`Chain`] and the operand after it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Link<T, Op> {
    /// The operator.
    pub operator: Op,
    /// The operand on its right.
    pub operand: T,
}

impl<T, Op> Chain<T, Op> {
    /// `first` and the operand of `second`, joined by its operator, then the links of `rest`.
    pub fn new(first: T, second: Link<T, Op>, rest: impl IntoIterator<Item = Link<T, Op>>) -> Self {
        Self {
            first: Box::new(first),
            links: std::iter::once(second).chain(rest).collect(),
        }
    }

    /// The first operand.
    pub fn first(&self) -> &T {
        &self.first
    }

    /// The first operand, to change it.
    pub fn first_mut(&mut self) -> &mut T {
        &mut self.first
    }

    /// Every operator with the operand after it, in order; at least one.
    pub fn links(&self) -> &[Link<T, Op>] {
        &self.links
    }

    /// Every operator with the operand after it, to change them.
    pub fn links_mut(&mut self) -> &mut [Link<T, Op>] {
        &mut self.links
    }

    /// The operands, in order; at least two.
    pub fn operands(&self) -> impl Iterator<Item = &T> {
        std::iter::once(&*self.first).chain(self.links.iter().map(|link| &link.operand))
    }

    /// The operators, in order; one fewer than the operands.
    pub fn operators(&self) -> impl Iterator<Item = &Op> {
        self.links.iter().map(|link| &link.operator)
    }
}

/// Which infix operator joins two operands: the operation, not its spelling (`<>` and `!=` are both
/// [`BinaryOp::NotEq`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BinaryOp {
    /// `+`.
    Add,
    /// `-`.
    Subtract,
    /// `*`.
    Multiply,
    /// `/`.
    Divide,
    /// `%`.
    Modulo,
    /// `||`.
    Concat,
    /// `AND`.
    And,
    /// `OR`.
    Or,
    /// `=`.
    Eq,
    /// `<>` or `!=`.
    NotEq,
    /// `<`.
    Lt,
    /// `<=`.
    LtEq,
    /// `>`.
    Gt,
    /// `>=`.
    GtEq,
    /// `IS DISTINCT FROM`.
    IsDistinctFrom,
    /// `IS NOT DISTINCT FROM`.
    IsNotDistinctFrom,
    /// `SIMILAR TO`.
    SimilarTo,
    /// `NOT SIMILAR TO`.
    NotSimilarTo,
    /// An operator only the dialect declares, its words upper-cased and joined by one space.
    Dialect(String),
}

/// A prefix or postfix operator.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UnaryOp {
    /// `+x`.
    Plus,
    /// `-x`.
    Minus,
    /// `NOT x`.
    Not,
    /// A prefix operator only the dialect declares, its words upper-cased.
    DialectPrefix(String),
    /// A postfix operator only the dialect declares, its words upper-cased.
    DialectPostfix(String),
}

/// What [`ExprKind::Is`] tests for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IsTest {
    /// `NULL`.
    Null,
    /// `TRUE`.
    True,
    /// `FALSE`.
    False,
    /// `UNKNOWN`.
    Unknown,
}

/// The right side of `IN`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum InSet {
    /// `IN (a, b)`.
    List(Vec<Expr>),
    /// `IN (query)`.
    Subquery(Box<Query>),
    /// Anything else, such as a parameter that holds an array.
    Expr(Box<Expr>),
}

/// A function call.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Call {
    /// The function's name.
    pub function: ObjectName,
    /// `ALL` or `DISTINCT` before the arguments.
    pub quantifier: Option<SetQuantifier>,
    /// The arguments, in order.
    pub args: Vec<Arg>,
}

/// One argument of a [`Call`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Arg {
    /// The `*` of `count(*)`.
    Wildcard(Wildcard),
    /// An expression.
    Expr(Expr),
}

/// The window of an [`ExprKind::WindowCall`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Over {
    /// `OVER name`.
    Name(Ident),
    /// `OVER (definition)`.
    Spec(Box<WindowSpec>),
}

/// One part of an [`ExprKind::KeywordCall`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum CallPart {
    /// A keyword, such as `FROM`.
    Keyword(Word),
    /// An argument.
    Expr(Expr),
}

/// A data type as written, its tokens spaced one way and its keywords in upper case.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TypeName {
    /// The text, such as `NUMERIC(10, 2)`.
    pub written: String,
    /// The type's source location.
    pub loc: Loc,
}

/// How a cast is spelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CastStyle {
    /// `CAST(x AS type)`.
    Function,
    /// `x::type`.
    DoubleColon,
}

/// `WHEN condition THEN result`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WhenBranch {
    /// The condition, or the value a simple `CASE` compares with.
    pub condition: Expr,
    /// The result.
    pub result: Expr,
}

/// Which quantifier an [`ExprKind::Quantified`] has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quantifier {
    /// `ANY`.
    Any,
    /// `ALL`.
    All,
    /// `SOME`.
    Some,
}

/// One field of an [`ExprKind::Struct`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StructField {
    /// The value.
    pub expr: Expr,
    /// The name after `AS`.
    pub name: Option<Ident>,
}
