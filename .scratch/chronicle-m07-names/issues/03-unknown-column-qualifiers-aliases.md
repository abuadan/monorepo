# M7-03 Unknown column, qualifiers and aliases

Type: task
Status: open
Blocked by: chronicle-m07-names/02

## Goal

Most broken models read a column that no longer exists. Resolve column references, qualifiers and `FROM` aliases.

## Slice

`SELECT o.amount FROM orders o` where `orders` has no `amount` reports `UnknownColumn` labelled at the use and at `CREATE TABLE orders`; `SELECT id FROM a JOIN b ON ...` with `id` in both reports `AmbiguousColumn`.

## Touches

- owned AST: `Expr::Column { qualifier, name }`, joins, aliases, select-list items
- catalog columns with `DataType`
- binder scopes for `FROM` bindings
- errors `UnknownColumn`, `AmbiguousColumn`, `UnknownQualifier`, `DuplicateAlias`

## Notes

- Columns get a typed `ColumnId` and the key `ObjectKey::Column { of, name }`; an unnamed output column is keyed `ColumnName::Position(n)` with a fingerprint beside it ([design.md, identity in the semantic model](../../../rust/crates/chronicle/design.md#identity-in-the-semantic-model)).

## Done when

Tests first (conventions.md).

- each error tested by kind and span, with secondary labels
- suggestions come from in-scope names only (`amout` → `amount`)
- select-list alias visibility follows the dialect (Postgres: in `ORDER BY`, not `WHERE`)

## Out of scope

- CTEs and subqueries (04)
- types (M8)

## Docs

- roadmap.md
