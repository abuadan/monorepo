# M20-06 Owned AST shape for core queries and expressions, and visitors

Type: task
Status: open
Blocked by: chronicle-m20-base/15 (15 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/15-no-stack-overflow.md`)

## Goal

Every core query and expression construct has a place in the owned AST, with nothing that changes a result dropped (D2; conventions R15; design.md, planner constraint 1). The shape is complete before binding grows (M22); unanalysed parts are `Unknown(NotChecked)` with a reason. Statements beyond queries (DML, DDL, access, descriptions) and their effects are 17.

## Slice

A library user lowers any core query to the owned AST, walks it with `Visit` and rewrites it with `VisitMut`.

## Touches

- every core query construct: select list, `WHERE`, joins with kind and condition, `GROUP BY`, `HAVING`, set operations with `ALL`/`DISTINCT`, windows and frames, `ORDER BY` with null ordering, `LIMIT`/`OFFSET`, `DISTINCT`/`DISTINCT ON`, casts as written, and expressions, with same-level chains as flat n-ary nodes (15)
- `Wildcard { qualifier, except, replace }`, the one node for `*` and its dialect spellings; the CST and AST keep `*` as written, and binding expands it later (D42, M22-08)
- operator identity (`BinaryOp::Add`); written equality and hashing that ignore spans and redundant parentheses (D24)
- `Visit` and `VisitMut`

## Notes

- Blocked by 15 because flat n-ary chains are part of the AST shape; the no-panic check over the Postgres corpus needs 08's corpus, and runs on it once 08 is resolved.
- Each `NotCheckedReason` for a missing *shape* disappears here. Parts that have a place but are not analysed yet stay `Unknown(NotChecked)` until the M22 slice that binds them; dialect syntax stays `DialectSyntax` until 07.
- `Statement::Error` already keeps text between statements that is no statement (D78).

## Done when

Tests first (conventions.md).

- lowering every case of the ANSI and Postgres corpora never panics (the Postgres corpus once 08 is resolved)
- `SELECT a + b ... GROUP BY a + b`: the two expressions are equal under written equality (meaning equality is M23)
- a visitor renames every column in a query, and a second visit finds only the new names
- `SELECT * EXCEPT (a)` and `SELECT t.*` lower to `Wildcard` with the qualifier and exceptions kept

## Out of scope

- statements beyond queries, constraints and effects (17); dialect lowering hooks (07); binding (M22); typing (M23)
- printing the AST back as SQL (`Display`): moved to later, until a front end needs it
- `PIVOT`, `UNPIVOT`, array-to-rows and path access: added when a dialect lowers them

## Docs

- design.md, the structures (owned AST), if the shape differs; `chronicle-ast` `//!` docs

## Comments

- 22 December 2026: a subquery inside an expression is not an operand in the views. The grammar parses `x IN (SELECT 1)` and `(SELECT 1) + 1` as a `BinaryExpression` with a `ParenthesizedQuery` child. `ParenthesizedQuery` is not an `Expr` in `chronicle-views`, so `Operand::cast` skips it. `BinaryExpr::operands` then gives one operand while `BinaryExpr::operators` gives one operator (15's J2 fix keeps the operator). The views' `BinaryExpr::lhs`/`rhs` had the same gap before 15. The cause is that the CST uses one kind, `ParenthesizedQuery`, for both a query term (`(SELECT 1) UNION (SELECT 2)`) and a scalar subquery in expression position. The clean fix belongs here, with the owned AST's subquery shape: the parser emits a distinct core kind for a subquery in expression position, with its own shape contract (D90). The views gain an `Expr` variant for it, the invariant in `chronicle/tests/invariants.rs` tightens back to operands equal to parts where the only other part is a subquery, and the tree snapshots change. Rejected for now: accepting `ParenthesizedQuery` itself as an `Expr` in the views, because every accessor that looks for an `Expr` among a node's children would then also find query-term parentheses (the M20-16/15/08 review, 22 December 2026).
