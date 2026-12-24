//! Queries: `SELECT`, set operations, `WITH`, and everything in a `SELECT`'s clauses.

use crate::{Chain, Expr, Extension, Ident, Loc, NotChecked, ObjectName, Values};

pub use chronicle_views::{NullsPlacement, SortDirection};

/// A clause's content beside the clause's own location, keyword included (`WHERE a > 1`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Located<T> {
    /// What the clause holds.
    pub value: T,
    /// The whole clause.
    pub loc: Loc,
}

/// A query: a top-level one, a subquery, a CTE's body or the query of `CREATE TABLE ... AS`.
///
/// `ORDER BY`, `LIMIT` and `FETCH` belong here, not to a [`Select`], because they apply to the whole
/// result: in `SELECT 1 UNION SELECT 2 ORDER BY 1` they sort the union.
#[derive(Eq)]
pub struct Query {
    /// `WITH`.
    pub with: Option<With>,
    /// What the query is made of.
    pub body: QueryBody,
    /// `ORDER BY`: its sort items, in order.
    pub order_by: Option<Located<Vec<SortItem>>>,
    /// `LIMIT`, with its `OFFSET`.
    pub limit: Option<Limit>,
    /// `OFFSET ... ROWS` and `FETCH FIRST ... ROWS`, the standard's own `LIMIT`.
    pub fetch: Option<Fetch>,
    /// The whole query. Brackets around it are included.
    pub loc: Loc,
}

/// What a [`Query`] is made of.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum QueryBody {
    /// One `SELECT`.
    Select(Box<Select>),
    /// Queries joined by `UNION`, `INTERSECT` or `EXCEPT`. A chain on one precedence level is one
    /// flat value; a tighter level is an operand of its own.
    SetOperation(Chain<QueryBody, SetOperator>),
    /// A bracketed query with a `WITH`, `ORDER BY`, `LIMIT` or `FETCH` of its own. Brackets around
    /// anything else change nothing and are dropped.
    Query(Box<Query>),
    /// `VALUES (1), (2)`.
    Values(Values),
    /// `TABLE t`: every column and row of a table.
    Table(ObjectName),
    /// A body of a shape not lowered yet.
    NotChecked(NotChecked),
}

/// A set operator with its quantifier, such as `UNION ALL`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SetOperator {
    /// Which operation.
    pub kind: SetOperatorKind,
    /// `ALL` or `DISTINCT`; `None` when neither is written.
    pub quantifier: Option<SetQuantifier>,
}

/// Which set operation a [`SetOperator`] is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SetOperatorKind {
    /// `UNION`.
    Union,
    /// `INTERSECT`.
    Intersect,
    /// `EXCEPT`.
    Except,
    /// An operator only the dialect declares, upper-cased.
    Dialect(String),
}

/// `ALL` or `DISTINCT`, after a set operator or before a function's arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SetQuantifier {
    /// `ALL`.
    All,
    /// `DISTINCT`.
    Distinct,
}

/// A `WITH` clause.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct With {
    /// Whether `RECURSIVE` is written.
    pub recursive: bool,
    /// The common table expressions, in order.
    pub ctes: Vec<Cte>,
    /// The whole clause.
    pub loc: Loc,
}

/// One common table expression of a [`With`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Cte {
    /// The name it defines.
    pub name: Ident,
    /// The column names after it, `c (a, b)`; empty when none are written.
    pub columns: Vec<Ident>,
    /// `MATERIALIZED` or `NOT MATERIALIZED`, when written.
    pub materialization: Option<Materialization>,
    /// The query in its brackets.
    pub query: Query,
    /// The whole expression, from its name.
    pub loc: Loc,
}

/// The materialization hint of a [`Cte`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Materialization {
    /// `MATERIALIZED`.
    Materialized,
    /// `NOT MATERIALIZED`.
    NotMaterialized,
}

/// A `SELECT`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Select {
    /// `ALL`, `DISTINCT` or `DISTINCT ON`, when written.
    pub quantifier: Option<Located<SelectQuantifier>>,
    /// The select list.
    pub items: Located<Vec<SelectItem>>,
    /// The comma-separated items of `FROM`, in order, each with its joins; empty without `FROM`.
    pub from: Vec<FromItem>,
    /// The condition of `WHERE`.
    pub where_clause: Option<Located<Expr>>,
    /// The keys of `GROUP BY`.
    pub group_by: Option<Located<Vec<Expr>>>,
    /// The condition of `HAVING`.
    pub having: Option<Located<Expr>>,
    /// The windows `WINDOW` names.
    pub windows: Option<Located<Vec<NamedWindow>>>,
    /// The condition of `QUALIFY`, which filters on a window's result. No core grammar produces it;
    /// a dialect lowers to it (M20-07).
    pub qualify: Option<Located<Expr>>,
    /// Clauses only the dialect has, lowered to extensions, in source order (M20-07).
    pub extensions: Vec<Extension>,
    /// Clauses and joins the dialect added, which have no place of their own until the dialect
    /// lowers them (M20-07), and any part of a shape not lowered yet, in source order.
    pub not_checked: Vec<NotChecked>,
    /// The whole `SELECT`, from its keyword to its last clause.
    pub loc: Loc,
}

/// What is written between `SELECT` and the select list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SelectQuantifier {
    /// `ALL`.
    All,
    /// `DISTINCT`.
    Distinct,
    /// `DISTINCT ON (keys)`. No core grammar produces it; a dialect lowers to it.
    DistinctOn(Vec<Expr>),
}

/// One item of a select list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SelectItem {
    /// `*`, `t.*` or a dialect's spelling of either.
    Wildcard(Wildcard),
    /// An expression, with its alias.
    Expr {
        /// The expression.
        expr: Expr,
        /// The name after it.
        alias: Option<Ident>,
    },
}

/// `*` and its dialect spellings, as written; binding expands it (D42).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Wildcard {
    /// The `t` of `t.*`.
    pub qualifier: Option<ObjectName>,
    /// The columns left out: `* EXCEPT (a, b)`.
    pub except: Vec<Ident>,
    /// The columns replaced: `* REPLACE (a + 1 AS a)`.
    pub replace: Vec<Replacement>,
    /// The whole item.
    pub loc: Loc,
}

/// One replaced column of a [`Wildcard`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Replacement {
    /// The value it takes.
    pub expr: Expr,
    /// The column replaced.
    pub column: Ident,
}

/// One comma-separated item of `FROM`: a table and the joins after it, in order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FromItem {
    /// The first table.
    pub table: TableRef,
    /// The joins, left to right.
    pub joins: Vec<Join>,
}

/// A table in `FROM` or after `JOIN`, with its alias.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableRef {
    /// Whether `LATERAL` is written: the table can read the ones before it in `FROM`. No core
    /// grammar produces it; a dialect lowers to it.
    pub lateral: bool,
    /// The table.
    pub source: TableSource,
    /// Its alias; the location includes `AS`.
    pub alias: Option<Located<Ident>>,
    /// The table and its alias.
    pub loc: Loc,
}

/// Where the rows of a [`TableRef`] come from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TableSource {
    /// A named table.
    Name(ObjectName),
    /// A subquery.
    Subquery(Box<Query>),
    /// A source of another shape, such as a dialect's own.
    NotChecked(NotChecked),
}

/// One join.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Join {
    /// Whether `NATURAL` is written.
    pub natural: bool,
    /// Which rows it keeps.
    pub kind: JoinKind,
    /// The table joined.
    pub table: TableRef,
    /// `ON` or `USING`, when written.
    pub condition: Option<JoinCondition>,
    /// The whole join, from its first keyword.
    pub loc: Loc,
}

/// Which rows a [`Join`] keeps.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum JoinKind {
    /// `JOIN` or `INNER JOIN`.
    Inner,
    /// `LEFT [OUTER] JOIN`.
    Left,
    /// `RIGHT [OUTER] JOIN`.
    Right,
    /// `FULL [OUTER] JOIN`.
    Full,
    /// `CROSS JOIN`.
    Cross,
    /// A join only the dialect declares: its words, upper-cased, such as `ASOF JOIN`.
    Dialect(String),
}

/// The condition of a [`Join`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum JoinCondition {
    /// `ON condition`.
    On(Expr),
    /// `USING (columns)`.
    Using(Vec<Ident>),
}

/// One key of an `ORDER BY`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SortItem {
    /// The expression sorted on.
    pub expr: Expr,
    /// The direction; `None` when it is left to the default.
    pub direction: Option<SortDirection>,
    /// Where nulls go; `None` when it is left to the default.
    pub nulls: Option<NullsPlacement>,
}

/// Which rows of a result a [`Limit`] or a [`Fetch`] keeps. `Count` is how each states how many.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RowRange<Count> {
    /// The first rows.
    Count(Count),
    /// Every row after the first ones.
    Offset(Box<Expr>),
    /// The first rows after some that are skipped.
    OffsetAndCount {
        /// How many rows are skipped.
        offset: Box<Expr>,
        /// How many of the rest are kept.
        count: Count,
    },
}

/// `[LIMIT count] [OFFSET offset]`, with one of the two at least.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Limit {
    /// Which rows are kept.
    pub rows: RowRange<Box<Expr>>,
    /// The whole clause.
    pub loc: Loc,
}

/// `[OFFSET offset ROWS] [FETCH FIRST ... ROWS ONLY]`, with one of the two at least.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fetch {
    /// Which rows are kept.
    pub rows: RowRange<FetchFirst>,
    /// The whole clause.
    pub loc: Loc,
}

/// `FETCH FIRST count ROWS ONLY`. `FIRST` and `NEXT` mean the same, as do `ROW` and `ROWS`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FetchFirst {
    /// How many; `None` when it is not written, which is one row.
    pub count: Option<FetchCount>,
    /// `WITH TIES`: the rows that sort equal to the last one too. `false` is `ONLY`.
    pub with_ties: bool,
}

/// How many rows a `FETCH FIRST` keeps.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FetchCount {
    /// `5 ROWS`.
    Rows(Box<Expr>),
    /// `5 PERCENT ROWS`: of all the rows.
    Percent(Box<Expr>),
}

/// `name AS (window)` in a `WINDOW` clause.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NamedWindow {
    /// The name it defines.
    pub name: Ident,
    /// The window.
    pub spec: WindowSpec,
}

/// A window's definition, in its brackets.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WindowSpec {
    /// The keys of `PARTITION BY`; empty when it is not written.
    pub partition_by: Vec<Expr>,
    /// The keys of `ORDER BY`; empty when it is not written.
    pub order_by: Vec<SortItem>,
    /// The frame, when written.
    pub frame: Option<WindowFrame>,
    /// The whole definition, brackets included.
    pub loc: Loc,
}

/// A window's frame, such as `ROWS BETWEEN 1 PRECEDING AND CURRENT ROW`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WindowFrame {
    /// What the bounds count.
    pub units: FrameUnits,
    /// Where the frame starts.
    pub start: FrameBound,
    /// Where it ends; `None` when only the start is written.
    pub end: Option<FrameBound>,
}

/// What a [`WindowFrame`]'s bounds count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameUnits {
    /// `ROWS`.
    Rows,
    /// `RANGE`.
    Range,
    /// `GROUPS`.
    Groups,
}

/// One bound of a [`WindowFrame`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FrameBound {
    /// `CURRENT ROW`.
    CurrentRow,
    /// `UNBOUNDED PRECEDING` or `UNBOUNDED FOLLOWING`.
    Unbounded(FrameSide),
    /// `n PRECEDING` or `n FOLLOWING`.
    Offset(Box<Expr>, FrameSide),
}

/// Which side of the current row a [`FrameBound`] is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameSide {
    /// `PRECEDING`.
    Preceding,
    /// `FOLLOWING`.
    Following,
}
