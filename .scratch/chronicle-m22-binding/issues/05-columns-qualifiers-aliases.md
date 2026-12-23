# M22-05 Unknown column, qualifiers and aliases

Type: task
Status: open
Blocked by: chronicle-m22-binding/02, chronicle-m22-binding/09 (chronicle-m20-base/29 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/29-literal-words.md`)

## Goal

Most broken models read a column that no longer exists. Resolve column references, qualifiers and `FROM` aliases.

## Slice

`SELECT o.amount FROM orders o` where `orders` has no `amount` reports `unknown-column` labelled at the use and at `CREATE TABLE orders`; `SELECT id FROM a JOIN b ON ...` with `id` in both reports `ambiguous-column`.

## Touches

- columns of relations defined in the project: ordinal, type *name* (resolved in M23), nullability as written (D7)
- binder scopes for `FROM` bindings, join kinds and `USING`
- errors `UnknownColumn`, `AmbiguousColumn`, `UnknownQualifier`, `DuplicateAlias`
- columns get a typed `ColumnId` and the key `ObjectKey::Column { of, name }`; an unnamed output column is `ColumnName::Position(n)` (design.md, identity)
- `BindingOptions` (created by M21-03) gains select-list alias visibility per clause, with which wins on a clash, and ordinals per clause, each with a test showing the difference between two dialects (D21, D90)
- "did you mean" over in-scope names only (D77)
- quoting is a dialect rule (D75): check BigQuery's behaviour for a backticked column path (`` SELECT `t.col` FROM t ``) before deciding how column paths split; real BigQuery SQL mixes a double-quoted alias, a backticked table path and `GROUP BY ALL` in one statement

## Done when

Tests first (conventions.md).

- each error tested by kind and span, with secondary labels
- suggestions come from in-scope names only (`amout` → `amount`)
- select-list alias visibility follows the dialect (Postgres: in `ORDER BY`, not in `WHERE`)
- a column of a relation whose columns are not all known is not an error (09 gives the state)

## Out of scope

- CTEs and subqueries (06); types (M23)

## Docs

- `chronicle-binder` `//!` docs
