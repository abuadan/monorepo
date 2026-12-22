//! The owned AST: what the catalog and the binder read, instead of the syntax tree.
//!
//! [`lower`] turns a parse into [`Statement`]s. Every type here owns its data. Every core query
//! construct has a place: a [`Query`] holds its `WITH`, its body and its `ORDER BY` and `LIMIT`; a
//! [`Select`] holds the other clauses; an [`Expr`] holds one expression. [`Visit`] reads all of it
//! and [`VisitMut`] rewrites it.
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
//! Two exceptions. In a [`NotChecked`] part brackets count, because lowering does not know which are
//! redundant. And until M20-17, statements that differ only in something lowering does not keep, such
//! as a column's `NOT NULL` ([`ColumnDef`]), are equal.
//!
//! # Lowering rules
//!
//! - `lower` takes the whole `Parse`, not a root node, because not every parse error leaves an
//!   `Error` node in the tree.
//! - Queries and expressions always lower. A node of a shape lowering does not expect, down to one
//!   extra word, is kept as [`NotChecked`] at its own location, never dropped (conventions.md R15).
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

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod expr;
mod lower;
mod query;
pub mod visit;

pub use chronicle_parser::DialectForm;
pub use expr::*;
pub use lower::lower;
pub use query::*;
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

/// A possibly qualified name, such as `schema.table`. Equality and hashing read only `parts`.
#[derive(Debug, Clone)]
pub struct ObjectName {
    /// The name's parts in order, schema first.
    pub parts: Vec<Ident>,
    /// The name's tokens in source order, whitespace and comments left out (`` `p`.s.t ``), for
    /// messages. It does not take part in equality.
    pub written: String,
    /// The whole name's source location.
    pub loc: Loc,
}

impl PartialEq for ObjectName {
    fn eq(&self, other: &Self) -> bool {
        self.parts == other.parts
    }
}

impl Eq for ObjectName {}

impl Hash for ObjectName {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.parts.hash(state);
    }
}

/// One statement of a file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Statement {
    /// `CREATE TABLE`, in any of its forms. Views are [`Statement::NotChecked`].
    CreateTable(CreateTable),
    /// A query.
    Query(Box<Query>),
    /// A statement Chronicle does not analyse yet; the whole statement is kept here.
    NotChecked(NotChecked),
    /// A statement with a syntax error, or one missing a part it needs.
    Error(Loc),
}

/// A `CREATE TABLE` statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CreateTable {
    /// The table being created.
    pub name: ObjectName,
    /// What defines the table's contents.
    pub body: TableBody,
    /// The columns of a column list, in source order; empty for `AS <query>`.
    pub columns: Vec<ColumnDef>,
    /// The table-level constraints of a column list (`PRIMARY KEY (..)`, `FOREIGN KEY (..)
    /// REFERENCES ..`, `CHECK (..)`, `UNIQUE (..)`), in source order; empty for `AS <query>`.
    pub constraints: Vec<TableConstraint>,
    /// The whole statement.
    pub loc: Loc,
}

/// One column of a `CREATE TABLE` column list. Its name and type are kept, every table it refers to
/// is in `references`, and every expression is in `not_checked`. Constraints without either, such as
/// `NOT NULL` and `PRIMARY KEY`, are not kept yet, so two columns that differ only in them are equal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColumnDef {
    /// The column's name.
    pub name: Ident,
    /// The data type as written (types are analysed in M23).
    pub data_type: String,
    /// The targets of `REFERENCES other (..)` on this column.
    pub references: Vec<ObjectName>,
    /// Expressions (`DEFAULT`, `CHECK`) and anything else not analysed yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole column definition.
    pub loc: Loc,
}

/// A table-level constraint of a `CREATE TABLE` column list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableConstraint {
    /// The targets of `FOREIGN KEY (..) REFERENCES other (..)`.
    pub references: Vec<ObjectName>,
    /// Expressions (`CHECK`) and anything else not analysed yet.
    pub not_checked: Vec<NotChecked>,
    /// The whole constraint.
    pub loc: Loc,
}

/// What a `CREATE TABLE` defines its table from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TableBody {
    /// A column list (or nothing), as in `CREATE TABLE t (id int)`.
    Columns,
    /// `AS <query>`, lowered exactly like a top-level query.
    Query(Box<Query>),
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
/// The first five stand for parts that have a place in the AST: the binder reports them until it
/// binds them, and lowering never makes them. Lowering makes the others.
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
    /// A statement of this kind, which is not lowered yet.
    StatementKind(StatementKind),
    /// `CREATE VIEW`.
    View,
    /// An expression in a `CREATE TABLE` column list (`DEFAULT`, `CHECK`, a generated column),
    /// which can hold functions or subqueries.
    ColumnExpression,
    /// A part of a shape not lowered yet.
    Other,
    /// Syntax the dialect added to the grammar (such as Snowflake's `QUALIFY` or `@stage`). The
    /// dialect declares no lowering for it yet (M20-07).
    DialectSyntax {
        /// The dialect's name, as `Parse::dialect` shows it.
        dialect: String,
        /// The name the dialect declared for the construct, such as `qualify`.
        construct: String,
        /// Which kind of grammar position the dialect added the construct to.
        form: DialectForm,
    },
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
    /// `WHERE`.
    Where,
    /// `GROUP BY`.
    GroupBy,
    /// `HAVING`.
    Having,
    /// `WINDOW`.
    Window,
    /// `ORDER BY`.
    OrderBy,
    /// `LIMIT`, with its `OFFSET`.
    Limit,
}

/// The kinds of statement that are lowered as [`NotChecked`].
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
    /// Any other statement, such as a dialect's own.
    Other,
}

#[cfg(test)]
mod tests {
    use super::*;
    use chronicle_lexer::{TextRange, TextSize};
    use chronicle_source::FileId;

    fn loc(start: u32, end: u32) -> Loc {
        Loc(Span {
            file: FileId(0),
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
