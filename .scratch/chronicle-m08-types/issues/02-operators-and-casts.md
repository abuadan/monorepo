# M8-02 Operators and implicit casts

Type: task
Status: open
Blocked by: chronicle-m08-types/01

## Goal

Operators need signatures too, and a planner needs to know which casts the checker inserted (planner constraints 2 and 3).

## Slice

`WHERE created_at > 'yesterday'` and `a + b` type-check; comparing a `jsonb` with an `int` reports `CannotCompare`.

## Touches

- operator signatures per dialect
- coercion rules
- the semantic model records the resolved signature and inserted casts

## Done when

Tests first (conventions.md).

- tests for arithmetic, comparison, `||`, `::` casts with expected result types
- test: `CannotCompare` kind and span
- test: resolved signature is reachable from each operator node

## Out of scope

- functions beyond the tracer (03)

## Docs

- roadmap.md
