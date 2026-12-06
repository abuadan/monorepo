# M7-06 Complete, Partial or Unresolved results

Type: task
Status: open
Blocked by: chronicle-m07-names/03

## Goal

A design rule: missing metadata never produces an error. Make the result type say how much was checked.

## Slice

`SELECT * FROM ext.events` where `ext.events` is unknown to an incomplete catalog prints a "can't verify" note rather than an error, and the CLI summary counts partial results.

## Touches

- binder result `Complete | Partial(reasons) | Unresolved(reasons)`
- catalog completeness flag per schema
- CLI rendering of partial results

## Done when

Tests first (conventions.md).

- test: `SELECT *` over an `Unknown` relation is `Partial` with a reason
- test: a definite miss against complete metadata is still an error
- test: an unknown column in an otherwise-known relation is `Partial` when the relation's columns are marked incomplete

## Out of scope

- drift-driven unknowns (M11-02)

## Docs

- design.md two rules
- roadmap.md
