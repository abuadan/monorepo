# M10-01 Relational IR per statement

Type: task
Status: open
Blocked by: chronicle-m07-names/04, chronicle-m07-names/08, chronicle-m07-names/15

## Goal

What each statement does to data, independent of dialect syntax, so optimisers, comparisons between states and duplicate detection are written once and work on every dialect, including ones written after them (decisions.md, 13 December 2026, D18). A crate on top of the semantic model (D21, D22); lineage does not depend on it. Renamed from "relational summary".

## Slice

Library users get the IR of each statement: scan, filter, project, join, aggregate, window, set operation, sort, limit, values, write and extension operators, each referring to the semantic model's ids and expressions.

## Touches

- IR types (public, read-only; no rewrite rules or cost, D14), in their own crate on top of the core
- join with kind, condition, and `USING` as an explicit merged column (D19)
- write: target, which source feeds each target column, kind (append, overwrite, update matched, delete)
- extension: column flow and row behaviour read from what the dialect declared (D21, D23)
- types reached through references to the semantic model, never copied (D20); IR facts carry certainty; the IR is per environment and engine

## Done when

Tests first (conventions.md).

- test: a single-use, non-recursive, non-materialised CTE and the same subquery give the same IR
- test: `USING` gives one merged output column, `ON` gives two
- test: filter attribution to the right source
- test: an `INSERT ... SELECT` records which source column feeds each target column
- test: a consumer written against the IR handles a test dialect's construct lowered to an `Extension` without change

## Notes

- Each part records which step produced it (CTE name, subquery alias or position); equality ignores that record (D19).
- Normalisation only where SQL defines sameness; no reordering or rewriting (D19).
- Settled (D20): the IR does not carry its own types and does not wait for M8.

## Out of scope

- derived properties: nullability, keys, fan-out, row bounds (a crate on top, D20)
- statistics (D16)

## Docs

- design.md building a planner
- roadmap.md relational IR
