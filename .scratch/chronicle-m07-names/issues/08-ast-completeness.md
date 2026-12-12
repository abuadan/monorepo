# M7-08 Owned AST completeness, visitors and printing

Type: task
Status: open
Blocked by: chronicle-m07-names/01

## Goal

Lints, migrations, lineage and a third-party planner need every core construct in the owned AST with nothing that changes a result dropped (planner constraint 1). This ticket can run in parallel with 02 to 07.

## Slice

Library users lower any file to the owned AST, walk it with `Visit`, rewrite it with `VisitMut` and print it back with `Display`.

## Touches

- owned AST for every core construct: joins with type and condition, set operations with `ALL`/`DISTINCT`, windows and frames, `ORDER BY` with null ordering, `LIMIT`/`OFFSET`, `DISTINCT ON`, casts, DML (`INSERT`/`UPDATE`/`DELETE`/`MERGE`), DDL (`CREATE`/`ALTER`/`DROP` with `IF [NOT] EXISTS`)
- `BinaryOp::Add`-style operator identity
- `Extension` variant and the `LowerHook` from M6
- `Visit`, `VisitMut`, `Display` for a target dialect

## Notes

- Each `NotCheckedReason` (chronicle-ast, added in M7-01) must disappear as its lowering lands. This ticket is done when no `NotCheckedReason` remains for the supported grammar.
- Where the owned AST lives is decided in M7-01 (recorded in decisions.md); this ticket follows it. Span-ignoring equality and the `Visit`/`VisitMut` shapes are implementation choices; the requirements are in roadmap.md, owned AST.

## Done when

Tests first (conventions.md).

- corpus round trip: lowering every corpus case never panics
- `SELECT a + b ... GROUP BY a + b` finds the two expressions equal
- a visitor renames every column in a query and `Display` prints valid SQL that re-parses to an equal AST

## Out of scope

- typing (M8)

## Docs

- roadmap.md
- design.md planner constraints
