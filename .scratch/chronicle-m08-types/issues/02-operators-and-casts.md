# M8-02 Operators and implicit casts

Type: task
Status: open
Blocked by: chronicle-m08-types/01, chronicle-m08-types/04, chronicle-m07-names/13

## Goal

Operators need signatures too, and a planner needs to know which casts the checker inserted (planner constraints 2 and 3).

## Slice

`WHERE created_at > 'yesterday'` and `a + b` type-check; comparing a `jsonb` with an `int` reports `CannotCompare`.

## Touches

- operator signatures per dialect
- coercion: the type checker applies the cast declarations from M8-04 (applicability, can fail, loses data; decisions.md D5 item 2) and declares Postgres's casts with them; it defines no cast model of its own (ownership clarified 14 December 2026)
- literal validation, run wherever a literal meets a known type, using the capability from M8-04: `'yesterday'` against a Postgres `timestamp` is valid in Postgres; a literal whose validity depends on an unstated setting (`DateStyle`) is `Unknown(SessionSetting)` (D5 item 1)
- the semantic model records the resolved signature and inserted casts
- constraint and default expressions stored by M7-12 and M7-13: a `CHECK` must be boolean and a `DEFAULT` must cast to its column's type by assignment; each problem is reported at the expression's span

## Done when

Tests first (conventions.md).

- tests for arithmetic, comparison, `||`, `::` casts with expected result types
- test: `CannotCompare` kind and span
- test: resolved signature is reachable from each operator node
- test: `CHECK (price + 'x')` reports a non-boolean check and `DEFAULT 'abc'` on an `int` column reports a failed cast, each at its span

## Out of scope

- functions beyond the tracer (03)
- evaluating a `CHECK` against literal values written by `INSERT` (chronicle-later)

## Docs

- roadmap.md
