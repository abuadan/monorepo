# M7-08 Owned AST completeness, lowering hooks, visitors and printing

Type: task
Status: open
Blocked by: chronicle-m07-names/01, chronicle-m06-dialects/03

## Goal

Every core construct and every dialect construct has a place in the owned AST, with nothing that changes a result dropped (planner constraint 1, conventions R15). Moved earlier (decisions.md, 13 December 2026, D2): the AST's *shape* is complete for core SQL before M7-02; analysis then grows by slice, and unanalysed parts are `Unknown(NotChecked)`. This ticket owns lowering for dialect syntax (D21), which removes the M6-03 / M6-04 / M7-08 circle.

## Slice

Library users lower any file to the owned AST, walk it with `Visit`, rewrite it with `VisitMut` and print it back with `Display`; a dialect construct lowers through its hook to a core building block or a declared `Extension`.

## Touches

- owned AST for every core construct: select list, `WHERE`, joins with type and condition, `GROUP BY`, `HAVING`, set operations with `ALL`/`DISTINCT`, windows and frames, `ORDER BY` with null ordering, `LIMIT`/`OFFSET`, `DISTINCT`/`DISTINCT ON`, casts, DML (`INSERT`/`UPDATE`/`DELETE`/`MERGE`), DDL (`CREATE`/`ALTER`/`DROP` with `IF [NOT] EXISTS`), column constraints (`PRIMARY KEY`, `UNIQUE`, `NOT NULL`, `CHECK`, `REFERENCES`; today column-level ones are dropped in `chronicle-ast/src/lower.rs`)
- core building blocks beyond ANSI that dialects opt into and bind their spelling to: `QUALIFY`, array-to-rows, `PIVOT`/`UNPIVOT`, `MERGE`, `LATERAL`, path access (D23 item 1)
- the lowering method on the M6-03 hook trait (`LowerHook`): dialect syntax lowers to core constructs, new expression syntax to function or operator calls (D23 item 2), otherwise to an `Extension` of one of three kinds (relation-producing, clause, statement) with the declarations binding needs (D23 item 4)
- statement effects recorded per statement: read, write (target, feeds, kind), schema change, session change, none (D23 item 5)
- `BinaryOp::Add`-style operator identity; written equality and hashing ignoring spans and redundant parentheses (D24 item 1)
- `Visit`, `VisitMut`, `Display` for a target dialect

## Notes

- Each `NotCheckedReason` for a *shape* (a construct with no place in the AST) disappears here. Parts that have a place but are not analysed yet stay `Unknown(NotChecked)` (M7-06) until the slice that analyses them.
- Where the owned AST lives is decided in M7-01 (recorded in decisions.md); this ticket follows it.

## Done when

Tests first (conventions.md).

- corpus round trip: lowering every corpus case never panics (which corpus: grooming item 9)
- `SELECT a + b ... GROUP BY a + b` finds the two expressions equal under written equality; meaning equality is M7-14
- a visitor renames every column in a query and `Display` prints valid SQL that re-parses to an equal AST
- a test dialect adds a clause that lowers to a core building block and a table source that lowers to a declared `Extension`, and neither is reported as `DialectSyntax`
- column-level `PRIMARY KEY`, `UNIQUE` and `NOT NULL` are kept in the AST (feeds M7-13)

## Out of scope

- typing (M8)
- binding what an `Extension` declares (each binding slice: M7-03, M7-04, M7-05)

## Docs

- roadmap.md owned AST
- design.md planner constraints
