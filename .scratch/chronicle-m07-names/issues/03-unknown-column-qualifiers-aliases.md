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
- catalog columns with a type *name*, resolved by the binder later (decisions.md D6; M8-05), and nullability as a column property (D7)
- binder scopes for `FROM` bindings
- errors `UnknownColumn`, `AmbiguousColumn`, `UnknownQualifier`, `DuplicateAlias`

## Notes

- Columns get a typed `ColumnId` and the key `ObjectKey::Column { of, name }`; an unnamed output column is keyed `ColumnName::Position(n)` ([design.md, identity in the semantic model](../../../rust/crates/chronicle/design.md#identity-in-the-semantic-model)). **Amended 13 December 2026 (decisions.md D24):** the core stores no fingerprint; fingerprints are built on top.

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

## Note (from M7-01 follow-ups, 12 December)

Quoting is a dialect rule (`Dialect::quoted_name`): BigQuery reads one backtick pair holding dots as a path for table names (`` `prod.s.test` `` is project `prod`, dataset `s`, table `test`). Column references are not split today. Before deciding, check BigQuery's behaviour for a backticked column path (`` SELECT `t.col` FROM t ``); its column names cannot contain `.`. Backticks and quoting are everywhere in real BigQuery SQL, e.g. the user's example `select COUNT(*) as "count" from `prod.s.test` GROUP BY ALL` (a double-quoted alias, a backticked table path, `GROUP BY ALL`): the BigQuery dialect and this ticket must handle all three.
