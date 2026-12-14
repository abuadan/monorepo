# M22-08 `*` expansion

Type: task
Status: open
Blocked by: chronicle-m22-binding/06, chronicle-m22-binding/09

## Goal

`SELECT *` is expanded by binding, so a model's columns are known and `Unknown(DependsOn)` stays rare (D42).

## Slice

`SELECT * EXCEPT (internal_id) FROM orders` expands to explicit column references, each pointing at the `*` span and at its origin column; `SELECT t.* FROM t JOIN u USING (id)` expands to `t`'s columns.

## Touches

- `Wildcard { qualifier, except, replace }` (M20-06) expanded into explicit column references when the inputs' columns are `Complete`
- `EXCEPT`/`EXCLUDE` naming a column that does not exist is an error; `REPLACE` keeps the replaced expression
- an `AtLeast` input gives an `AtLeast` output with the known columns; an input with nothing known gives one `Unknown(NoSource)` root with the fix "declare or refresh this source"
- inside a view, expansion timing follows the dialect's re-resolution policy (D13, 07)
- the CST and AST keep `*` as written

## Done when

Tests first (conventions.md).

- the slice expands with spans pointing at `*` and origins at each source column
- a downstream model reading a column the `*` excluded is `unknown-column`
- `*` over an input with no known columns gives one root cause, and every column read through it is `Unknown(DependsOn)` with that root

## Out of scope

- lint rules about `*` (M26)

## Docs

- design.md, the structures (semantic model), if the rules differ
