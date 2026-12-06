# M10-06 Planner door check

Type: task
Status: open
Blocked by: chronicle-m10-lineage/01, chronicle-m08-types/02

## Goal

Chronicle does not build a planner, but must keep the door open for others (design.md constraints 1 to 7).

## Slice

A test-only crate outside Chronicle turns `SELECT a + b FROM t WHERE c > 1` into `Project(Filter(Scan))` using only public API.

## Touches

- a test crate; possibly visibility fixes in AST, semantic model and summary

## Done when

Tests first (conventions.md).

- the test crate builds and its test passes without reading the CST
- no `LogicalPlan`, `Rule` or planner hook added to any Chronicle crate

## Out of scope

- a real planner

## Docs

- design.md building a planner: done
