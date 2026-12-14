# M20-06 Owned AST shape for core SQL, visitors and printing

Type: task
Status: open

## Goal

Every core construct has a place in the owned AST, with nothing that changes a result dropped (D2; conventions R15; design.md, planner constraint 1). The shape is complete before binding grows (M22); unanalysed parts are `Unknown(NotChecked)` with a reason.

## Slice

A library user lowers any core-SQL file to the owned AST, walks it with `Visit`, rewrites it with `VisitMut` and prints it back with `Display`.

## Touches

- every core construct: select list, `WHERE`, joins with kind and condition, `GROUP BY`, `HAVING`, set operations with `ALL`/`DISTINCT`, windows and frames, `ORDER BY` with null ordering, `LIMIT`/`OFFSET`, `DISTINCT`/`DISTINCT ON`, casts as written, DML (`INSERT`/`UPDATE`/`DELETE`/`MERGE`), DDL (`CREATE`/`ALTER`/`DROP`, `IF [NOT] EXISTS`), column constraints (`PRIMARY KEY`, `UNIQUE`, `NOT NULL`, `CHECK`, `REFERENCES`; today the column-level ones are dropped in `chronicle-ast/src/lower.rs`), access statements (`GRANT`, `REVOKE`; D15) and descriptions (`COMMENT`; D17)
- `Wildcard { qualifier, except, replace }`, the one node for `*` and its dialect spellings; the CST and AST keep `*` as written, and binding expands it later (D42, M22-08)
- shapes for the core building blocks beyond ANSI (`QUALIFY`, array-to-rows, `PIVOT`/`UNPIVOT`, `LATERAL`, path access), so 07 has somewhere to lower dialect spellings to (D23)
- the `Extension` node with its three kinds (relation-producing, clause, statement) as shape only; 07 fills it from hooks
- statement effects recorded for core statements: read, write (target, feeds, kind), schema change, session change, none (D23)
- operator identity (`BinaryOp::Add`); written equality and hashing that ignore spans and redundant parentheses (D24)
- `Visit`, `VisitMut` and `Display` for a target dialect

## Notes

- Each `NotCheckedReason` for a missing *shape* disappears here. Parts that have a place but are not analysed yet stay `Unknown(NotChecked)` until the M22 slice that binds them; dialect syntax stays `DialectSyntax` until 07.
- `Statement::Error` already keeps text between statements that is no statement (D78).

## Done when

Tests first (conventions.md).

- lowering every case of the ANSI and Postgres corpora never panics (08 for the Postgres corpus)
- `SELECT a + b ... GROUP BY a + b`: the two expressions are equal under written equality (meaning equality is M23)
- a visitor renames every column in a query, and `Display` prints SQL that re-parses to an equal AST
- `SELECT * EXCEPT (a)` and `SELECT t.*` lower to `Wildcard` with the qualifier and exceptions kept
- column-level `PRIMARY KEY`, `UNIQUE` and `NOT NULL` are kept (feeds constraints, M23)

## Out of scope

- dialect lowering hooks (07); binding (M22); typing (M23)

## Docs

- design.md, the structures (owned AST), if the shape differs; `chronicle-ast` `//!` docs
