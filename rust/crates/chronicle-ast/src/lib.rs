//! The owned AST: what the catalog and the binder read, instead of the syntax tree.
//!
//! [`lower`] turns a parse into [`Statement`]s. Every type here owns its data. Every core construct
//! has a place: each kind of statement is a type of its own, and [`Statement::effect`] says what it
//! does to the database; a [`Query`] holds its `WITH`, its body and its `ORDER BY` and `LIMIT`; a
//! [`Select`] holds the other clauses; an [`Expr`] holds one expression. An [`Extension`] holds
//! dialect syntax with no core construct. [`Visit`] reads all of it and [`VisitMut`] rewrites it.
//!
//! `lower` builds the statements `ansi`'s grammar parses: queries, `INSERT`, `UPDATE`, `DELETE`,
//! `MERGE`, `CREATE TABLE`, `CREATE VIEW`, `ALTER TABLE` and `DROP`. The other nodes, among them
//! [`QueryBody::Values`], [`Select::qualify`] and [`Extension`], are shapes for a dialect's lowering
//! to build (M20-07).
//!
//! # Written equality
//!
//! Two values are equal when they are written the same way (D24). Equality and hashing ignore how
//! the source was laid out: spacing, comments, redundant parentheses, locations ([`Loc`]) and a name's written text
//! ([`ObjectName::written`]) do not count, so `` `a.b` `` and `` `a`.`b` `` under a path quote are
//! equal. How a part was quoted counts, because a dialect may fold quoted and unquoted parts
//! differently; whether two names mean the same table is the binder's question. The case of a keyword
//! does not count; the case of a name does, a type's name and the field of `EXTRACT` included.
//!
//! Words that add nothing do not count either: `TEMP` is `TEMPORARY`, and `ADD a int` is
//! `ADD COLUMN a int`. One exception: in a [`NotChecked`] part, and an [`Extension`]'s tokens,
//! brackets count, because lowering does not know which are redundant.
//!
//! # Lowering rules
//!
//! - `lower` takes the whole `Parse`, not a root node, because not every parse error leaves an
//!   `Error` node in the tree.
//! - [`Statement::Error`] stands for a syntax error and nothing else. A statement that parsed and
//!   cannot be lowered is [`Statement::NotChecked`], with its reason. So is a statement whose only
//!   error is a construct its dialect does not read yet ([`NotCheckedReason::NotSupportedYet`]).
//! - Queries and expressions always lower. A node of a shape lowering does not expect, down to one
//!   extra word, is kept as [`NotChecked`] at its own location, never dropped (conventions.md R15),
//!   and its reason ([`UnexpectedShape`]) names the node and what lowering looked for in it.
//!   A statement or a constraint keeps the parts it knows, and what is left over goes into its
//!   `not_checked`.
//! - Whether a part is analysed is not lowering's question. A clause that has a place is lowered
//!   into it, and the binder reports it as not checked until it binds it.
//! - A chain of same-level, left-associative operators is one flat [`Chain`], like its syntax node,
//!   so `(a + b) - c` is the chain `a + b - c`, and depth never grows with a chain's length.
//! - `ORDER BY` and `LIMIT` belong to the [`Query`], also where the grammar puts them in the last
//!   `SELECT` of a set operation.
//! - Bracketed query bodies are unwrapped at any depth: `((SELECT ...))` lowers like the bare
//!   `SELECT`, wherever a query stands. Brackets around a query with a `WITH`, `ORDER BY` or
//!   `LIMIT` of its own stay when they are part of a larger query ([`QueryBody::Query`]).
//! - A subquery's location includes its parentheses, also for `EXISTS (SELECT ...)`, whose syntax
//!   node is a bare query: the location is widened to the enclosing `(` and `)`.

mod declared;
mod effect;
mod expr;
mod lower;
mod nested;
mod query;
mod statement;
mod token;
pub mod visit;

pub use chronicle_language::{Keyword, Word};
pub use chronicle_parser::DialectForm;
pub use chronicle_syntax::SyntaxKind;
pub use declared::{ConstructName, DialectName};
pub use effect::*;
pub use expr::*;
pub use lower::lower;
pub use query::*;
pub use statement::*;
pub use token::{KnownToken, KnownWord};
pub use visit::{Visit, VisitMut};

use std::hash::{Hash, Hasher};

use chronicle_lexer::IdentifierQuote;
use chronicle_source::Span;

/// Where a value came from. It always compares equal and hashes to nothing, so deriving
/// `PartialEq`, `Eq` and `Hash` on a type that holds one ignores the location.
#[derive(Debug, Clone)]
pub struct Loc(pub Span);

impl PartialEq for Loc {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Loc {}

impl Hash for Loc {
    fn hash<H: Hasher>(&self, _: &mut H) {}
}

/// How a name part was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Quote {
    /// A plain word.
    Unquoted,
    /// Between this quote's delimiters.
    Delimited(IdentifierQuote),
}

/// One name part. `value` has its quotes removed and is not case-folded: folding is the binder's
/// job.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Ident {
    /// The text, unquoted.
    pub value: String,
    /// How it was written.
    pub quote: Quote,
    /// The part's source location.
    pub loc: Loc,
}

/// A possibly qualified name, such as `schema.table`. Equality and hashing read only its parts.
#[derive(Debug, Clone)]
pub struct ObjectName {
    /// What stands before the name's own name, outermost first: `catalog.schema`. Empty for a name
    /// without a qualifier.
    pub qualifiers: Vec<Ident>,
    /// The last part: the object's own name.
    pub name: Ident,
    /// The name's tokens in source order, whitespace and comments left out (`` `p`.s.t ``), for
    /// messages. It does not take part in equality.
    pub written: String,
    /// The whole name's source location.
    pub loc: Loc,
}

impl ObjectName {
    /// The name's parts in order: the qualifiers, then its own name.
    pub fn parts(&self) -> impl DoubleEndedIterator<Item = &Ident> {
        self.qualifiers.iter().chain(std::iter::once(&self.name))
    }

    /// How many parts the name has: at least one.
    pub fn part_count(&self) -> usize {
        self.qualifiers.len() + 1
    }
}

impl PartialEq for ObjectName {
    fn eq(&self, other: &Self) -> bool {
        self.qualifiers == other.qualifiers && self.name == other.name
    }
}

impl Eq for ObjectName {}

impl Hash for ObjectName {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.qualifiers.hash(state);
        self.name.hash(state);
    }
}

/// A part of the SQL that Chronicle does not analyse yet. It is kept, with its exact location, so
/// that nothing is silently dropped; a tool reports it as "not checked", which is not an error.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NotChecked {
    /// Why the part is not analysed.
    pub reason: NotCheckedReason,
    /// The part's tokens in source order, without whitespace and comments and with keywords in
    /// upper case, so that two different parts are never equal. Brackets count here, because
    /// lowering does not know which are redundant in a part it does not read. They can hold
    /// literals, so, as for [`Literal::written`], no message shows them (R10).
    pub tokens: Vec<String>,
    /// The part's source location.
    pub loc: Loc,
}

/// Why a part is [`NotChecked`]. Each reason goes away when the part it stands for is analysed.
///
/// Most stand for parts that have a place in the AST: the binder reports them until it binds them.
/// Lowering makes only [`UnexpectedShape`](Self::UnexpectedShape),
/// [`NotSupportedYet`](Self::NotSupportedYet), [`DialectSyntax`](Self::DialectSyntax) and, for a dialect's statement no construct declares,
/// [`StatementKind::Other`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NotCheckedReason {
    /// A clause of a `SELECT` that is not analysed yet. A subquery or a dialect's syntax inside
    /// the clause is a part of its own, with its own reason.
    Clause(Clause),
    /// A query with a `WITH` clause.
    WithClause,
    /// A query made with `UNION`, `INTERSECT` or `EXCEPT`.
    SetOperation,
    /// A subquery in `FROM`.
    SubqueryInFrom,
    /// A subquery anywhere else in a `SELECT`: its list, `WHERE`, `ON`, `HAVING`, `GROUP BY`,
    /// `ORDER BY` or any expression.
    SubqueryInExpression,
    /// The rows of `VALUES`, where a query stands.
    Values,
    /// A statement of this kind.
    StatementKind(StatementKind),
    /// `CREATE VIEW`.
    View,
    /// An expression in a `CREATE TABLE` column list (`DEFAULT`, `CHECK`, a generated column),
    /// which can hold functions or subqueries.
    ColumnExpression,
    /// The body of a function.
    FunctionBody,
    /// Dialect syntax that is lowered to an [`Extension`].
    Extension {
        /// The dialect's name for the construct ([`Extension::construct`]).
        construct: ConstructName,
    },
    /// A statement with a construct its dialect lists as not supported yet (D93). Nothing after
    /// the construct was parsed, so what the statement does or defines is not known.
    NotSupportedYet {
        /// The dialect's name, as `Parse::dialect` shows it.
        dialect: DialectName,
        /// The words the construct begins with, or the name the dialect gives it in messages.
        construct: ConstructName,
        /// The node of the statement, up to where the parser stopped, or `None` if the statement
        /// begins with the construct.
        statement: Option<SyntaxKind>,
    },
    /// A part of a shape lowering does not know, and what it looked for there.
    UnexpectedShape(UnexpectedShape),
    /// Syntax the dialect added to the grammar (such as Snowflake's `QUALIFY` or `@stage`). The
    /// dialect declares no lowering for it yet (M20-07).
    DialectSyntax {
        /// The dialect's name, as `Parse::dialect` shows it.
        dialect: DialectName,
        /// What the dialect calls the construct (`AddedConstruct::name`), such as `QUALIFY`.
        construct: ConstructName,
        /// Which kind of grammar position the dialect added the construct to.
        form: DialectForm,
    },
}

/// What lowering looked for in a node and did not find. The node is the one whose shape is not
/// known, which can lie inside the part that is kept whole for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct UnexpectedShape {
    /// The kind of the node.
    pub node: SyntaxKind,
    /// What should have come next in it.
    pub expected: ExpectedPart,
}

/// What lowering expects at a place in a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExpectedPart {
    /// This keyword or symbol, such as `INTO` or `(`.
    Token(KnownToken),
    /// One of these keywords.
    OneOf(&'static [KnownToken]),
    /// Any keyword or symbol, such as an operator.
    AnyWord,
    /// Any keyword; a symbol is none.
    AnyKeyword,
    /// A node of this kind.
    Node(SyntaxKind),
    /// No second node of this kind.
    OnlyOne(SyntaxKind),
    /// A statement.
    Statement,
    /// What a query holds: a `SELECT`, a set operation or a query in brackets.
    QueryBody,
    /// A clause of a `SELECT`.
    Clause,
    /// A table in `FROM`, or a join.
    Table,
    /// A column or a constraint.
    ColumnOrConstraint,
    /// An expression.
    Expression,
    /// A number, a string or a parameter.
    Literal,
    /// A name.
    Name,
    /// Nothing more.
    End,
}

/// A clause of a `SELECT`, or a smaller part of one that is analysed on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Clause {
    /// `DISTINCT` or `ALL`, before the select list.
    Quantifier,
    /// The select list, without the `SELECT` keyword.
    SelectList,
    /// The alias of a table or subquery in `FROM`.
    TableAlias,
    /// A join: its kind, its condition and its table's alias. The table itself is a part of its
    /// own.
    Join,
    /// `LATERAL`, before a table in `FROM`.
    Lateral,
    /// `WHERE`.
    Where,
    /// `GROUP BY`.
    GroupBy,
    /// `HAVING`.
    Having,
    /// `WINDOW`.
    Window,
    /// `QUALIFY`.
    Qualify,
    /// `ORDER BY`.
    OrderBy,
    /// `LIMIT`, with its `OFFSET`.
    Limit,
    /// `OFFSET ... ROWS` and `FETCH FIRST ... ROWS`.
    Fetch,
}

/// The kinds of statement that are not analysed yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StatementKind {
    /// `INSERT`.
    Insert,
    /// `UPDATE`.
    Update,
    /// `DELETE`.
    Delete,
    /// `MERGE`.
    Merge,
    /// `ALTER`.
    Alter,
    /// `DROP`.
    Drop,
    /// `TRUNCATE`.
    Truncate,
    /// `CREATE SCHEMA`.
    CreateSchema,
    /// `CREATE INDEX`.
    CreateIndex,
    /// `CREATE SEQUENCE`.
    CreateSequence,
    /// `CREATE FUNCTION`.
    CreateFunction,
    /// `SET`.
    Set,
    /// `USE`.
    Use,
    /// Transaction control, such as `COMMIT`.
    Transaction,
    /// `GRANT`.
    Grant,
    /// `REVOKE`.
    Revoke,
    /// `CREATE POLICY`.
    CreatePolicy,
    /// `COMMENT ON`.
    Comment,
    /// Any other statement, such as a dialect's own.
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chronicle_lexer::{TextRange, TextSize};
    use chronicle_source::SourceMap;

    fn loc(start: u32, end: u32) -> Loc {
        Loc(Span {
            file: SourceMap::new().add("test.sql", "").unwrap(),
            range: TextRange::new(TextSize::from(start), TextSize::from(end)),
        })
    }

    fn ident(start: u32) -> Ident {
        Ident {
            value: "t".into(),
            quote: Quote::Unquoted,
            loc: loc(start, start + 1),
        }
    }

    #[test]
    fn loc_never_affects_equality() {
        assert_eq!(ident(0), ident(40));
        let mut a = std::collections::HashSet::new();
        a.insert(ident(0));
        assert!(a.contains(&ident(9)));
    }
}
