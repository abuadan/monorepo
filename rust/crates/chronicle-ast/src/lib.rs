//! The owned AST: what the catalog and the binder read, instead of the syntax tree.
//!
//! [`lower`] turns a parse into [`Statement`]s. Every type here owns its data, and equality and
//! hashing ignore how the source was laid out: locations ([`Loc`]) and a name's written text
//! ([`ObjectName::written`]) do not count, so `` `a.b` `` and `` `a`.`b` `` under a path quote are
//! equal. How a part was quoted counts, because a dialect may fold quoted and unquoted parts
//! differently; whether two names mean the same table is the binder's question.
//!
//! # Lowering rules
//!
//! - `lower` takes the whole `Parse`, not a root node, because not every parse error leaves an
//!   `Error` node in the tree.
//! - Bracketed query bodies are unwrapped at any depth: `((SELECT ...))` lowers like the bare
//!   `SELECT`, at top level and after `CREATE TABLE ... AS`.
//! - A subquery's location includes its parentheses, also for `EXISTS (SELECT ...)`, whose syntax
//!   node is a bare query: the location is widened to the enclosing `(` and `)`.
//! - A bracketed part that is not checked (a set operation, a `WITH`) is reported at the location
//!   of the whole bracketed part, brackets included.

// Library code must not panic on caller-controlled input (chronicle/conventions.md R4).
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]

mod lower;

pub use chronicle_parser::DialectForm;
pub use lower::lower;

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
    /// A `SELECT` query.
    Query(Query),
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

/// One column of a `CREATE TABLE` column list. Nothing in it is dropped: its name and type are kept,
/// every table it refers to is in `references`, and every expression is in `not_checked`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ColumnDef {
    /// The column's name.
    pub name: Ident,
    /// The data type as written (types are analysed in M8).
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
    /// `AS <select>`, lowered exactly like a top-level query.
    Query(Query),
    /// `AS <query>` whose query a top-level statement would lower to
    /// [`Statement::NotChecked`], such as a set operation.
    NotChecked(NotChecked),
}

/// A part of the SQL that Chronicle does not analyse yet. It is kept, with its exact location, so
/// that nothing is silently dropped; a tool reports it as "not checked", which is not an error.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NotChecked {
    /// Why the part is not analysed.
    pub reason: NotCheckedReason,
    /// The part's source location.
    pub loc: Loc,
}

/// Why a part is [`NotChecked`]. Each reason goes away when the lowering it stands for lands
/// (M7-08 is done when none is left for the supported grammar).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NotCheckedReason {
    /// A query with a `WITH` clause (planned in M7-04).
    WithClause,
    /// A query made with `UNION`, `INTERSECT` or `EXCEPT` (planned in M7-04).
    SetOperation,
    /// A subquery in `FROM` (planned in M7-04).
    SubqueryInFrom,
    /// A subquery anywhere else in a `SELECT`: its list, `WHERE`, `ON`, `HAVING`, `GROUP BY`,
    /// `ORDER BY` or any expression (planned in M7-04).
    SubqueryInExpression,
    /// A statement of this kind, which is not lowered yet.
    StatementKind(StatementKind),
    /// `CREATE VIEW` (planned in M7-05).
    View,
    /// An expression in a `CREATE TABLE` column list (`DEFAULT`, `CHECK`, a generated column),
    /// which can hold functions or subqueries (checked from M7-03 and M8).
    ColumnExpression,
    /// A query body or `FROM` item of a shape not lowered yet.
    Other,
    /// Syntax the dialect added to the grammar (such as Snowflake's `QUALIFY` or `@stage`). The
    /// dialect declares no lowering for it yet (planned with the dialect hooks, M6-03/M6-04).
    DialectSyntax {
        /// The dialect's name, as `Parse::dialect` shows it.
        dialect: String,
        /// The name the dialect declared for the construct, such as `qualify`.
        construct: String,
        /// Which kind of grammar position the dialect added the construct to.
        form: DialectForm,
    },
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

/// A query statement.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Query {
    /// The `SELECT` it runs.
    pub select: Select,
    /// The whole statement.
    pub loc: Loc,
}

/// A `SELECT`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Select {
    /// Every item in `FROM`, joined ones included, in source order.
    pub from: Vec<FromItem>,
    /// The outermost subqueries outside `FROM` (in the select list, `WHERE`, `ON`, ...), in source
    /// order, each kept as not checked so that no part of the statement is dropped.
    pub not_checked: Vec<NotChecked>,
    /// The whole `SELECT`, from its keyword to its last clause.
    pub loc: Loc,
}

/// One item of a `FROM` clause.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FromItem {
    /// A named table.
    Table(ObjectName),
    /// An item that is not a plain table, such as a subquery.
    NotChecked(NotChecked),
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
