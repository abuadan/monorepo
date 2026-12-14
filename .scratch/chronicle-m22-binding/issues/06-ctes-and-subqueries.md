# M22-06 CTEs and subqueries

Type: task
Status: open
Blocked by: chronicle-m22-binding/05

## Goal

Real models are mostly CTEs. Scope rules must be right before lineage and the operator tree build on them.

## Slice

A model with a CTE chain, a correlated subquery and a `UNION` resolves cleanly; a wrong CTE column count or a duplicate CTE is an error at the right span.

## Touches

- binder scopes: CTE visibility, `RECURSIVE`, shadowing, correlation, `LATERAL`
- the output columns of every query and subquery, with a synthesised entry for each set-operation column and each `USING` column (D28)
- column derivation: which columns feed each output column, and which only filter or join (D26, D28)
- CTEs and subqueries get `LocalId`s and `ObjectKey::Local { owner, path }` keys; unnamed subqueries carry a position segment; a duplicate CTE makes its key `Ambiguous` (design.md, identity)
- today a query with `WITH` lowers to `NotChecked`, so CTE names are never reported as unknown tables; this ticket binds `WITH` and removes that reason

## Done when

Tests first (conventions.md).

- single-file tests for CTE visibility order, `RECURSIVE`, a CTE shadowing a table, and a correlated reference to an outer column
- errors `DuplicateCte`, `CteColumnArity` and `SetOperationArity` tested by kind and span
- the semantic model exposes the output columns of every query and subquery, synthesised entries included, and the derivation of each (design.md, planner constraint 2)

## Out of scope

- views (07); the operator tree (11)

## Docs

- `chronicle-binder` `//!` docs
