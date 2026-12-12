# M7-04 CTEs and subqueries

Type: task
Status: open
Blocked by: chronicle-m07-names/03

## Goal

Real models are mostly CTEs. Scope rules must be right before lineage builds on them.

## Slice

A model with a CTE chain, a correlated subquery and a `UNION` resolves cleanly; a wrong CTE column count or a duplicate CTE is an error at the right span.

## Touches

- owned AST: `With`, `Cte`, `SetExpr`, subqueries in `FROM`/`WHERE`/select list
- binder scopes: CTE visibility, `RECURSIVE`, shadowing, correlation, output schema of every query and subquery

## Notes

- CTEs and subqueries get `LocalId`s and `ObjectKey::Local { owner, path }` keys; unnamed subqueries carry a position segment plus an AST fingerprint, so the fingerprint's hash function must be chosen here (stable across Rust releases; hand-written or an approved crate) ([design.md, identity in the semantic model](../../../rust/crates/chronicle/design.md#identity-in-the-semantic-model)). A duplicate CTE makes its key `Ambiguous`.

- In M7-01 a query with a `WITH` clause lowers to `NotChecked` (top level and `CREATE TABLE ... AS`), so CTE names are never reported as unknown tables; this ticket lowers `WITH` and replaces that, including the "CTE shadowing a table" test below.

## Done when

Tests first (conventions.md).

- single-file tests with no catalog for: CTE visibility order, `RECURSIVE`, a CTE shadowing a table, correlated reference to an outer column
- errors `DuplicateCte`, `CteColumnArity`, `SetOperationArity` tested by kind and span
- the semantic model exposes the output schema of every query and subquery (planner constraint 2)

## Out of scope

- views (05)

## Docs

- roadmap.md
