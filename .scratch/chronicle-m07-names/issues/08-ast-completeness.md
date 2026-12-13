# M7-08 Owned AST shape for core SQL, visitors and printing

Type: task
Status: open
Blocked by: chronicle-m07-names/01

## Goal

Every core construct has a place in the owned AST, with nothing that changes a result dropped (planner constraint 1, conventions R15). Moved earlier (decisions.md, 13 December 2026, D2): the AST's *shape* is complete for core SQL before M7-02; analysis then grows by slice, and unanalysed parts are `Unknown(NotChecked)`. Lowering dialect syntax through hooks is split out to M7-15 so this ticket does not wait for M6-03.

## Slice

Library users lower any core-SQL file to the owned AST, walk it with `Visit`, rewrite it with `VisitMut` and print it back with `Display`.

## Touches

- owned AST for every core construct: select list, `WHERE`, joins with type and condition, `GROUP BY`, `HAVING`, set operations with `ALL`/`DISTINCT`, windows and frames, `ORDER BY` with null ordering, `LIMIT`/`OFFSET`, `DISTINCT`/`DISTINCT ON`, casts, DML (`INSERT`/`UPDATE`/`DELETE`/`MERGE`), DDL (`CREATE`/`ALTER`/`DROP` with `IF [NOT] EXISTS`), column constraints (`PRIMARY KEY`, `UNIQUE`, `NOT NULL`, `CHECK`, `REFERENCES`; today column-level ones are dropped in `chronicle-ast/src/lower.rs`)
- AST shapes for the core building blocks beyond ANSI (`QUALIFY`, array-to-rows, `PIVOT`/`UNPIVOT`, `LATERAL`, path access; D23 item 1), so M7-15 has somewhere to lower dialect spellings to
- the `Extension` node with its three kinds (relation-producing, clause, statement) as AST shape only; filling it from dialect hooks is M7-15
- statement effects recorded for core statements: read, write (target, feeds, kind), schema change, session change, none (D23 item 5)
- `BinaryOp::Add`-style operator identity; written equality and hashing ignoring spans and redundant parentheses (D24 item 1)
- `Visit`, `VisitMut`, `Display` for a target dialect

## Notes

- Each `NotCheckedReason` for a core *shape* (a construct with no place in the AST) disappears here. Parts that have a place but are not analysed yet stay `Unknown(NotChecked)` (M7-06) until the slice that analyses them. Dialect syntax stays `DialectSyntax` until M7-15.
- Where the owned AST lives is decided in M7-01 (recorded in decisions.md); this ticket follows it.

## Done when

Tests first (conventions.md).

- lowering every core-SQL corpus case never panics (which corpus: grooming item 9)
- `SELECT a + b ... GROUP BY a + b` finds the two expressions equal under written equality; meaning equality is M7-14
- a visitor renames every column in a query and `Display` prints valid SQL that re-parses to an equal AST
- column-level `PRIMARY KEY`, `UNIQUE` and `NOT NULL` are kept in the AST (feeds M7-13)

## Out of scope

- dialect lowering hooks (M7-15)
- typing (M8)
- binding (each binding slice: M7-02 to M7-05)

## Docs

- roadmap.md owned AST
- design.md planner constraints
