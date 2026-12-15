# M20-17 Owned AST shape for statements, constraints and effects

Type: task
Status: open
Blocked by: chronicle-m20-base/06

## Goal

Every core statement beyond queries has a place in the owned AST, and each records what it does to the database (D2, D23; conventions R15). Split from 06 on 14 December 2026, so the query shape can land first.

## Slice

`INSERT INTO t SELECT ...`, `CREATE TABLE t (id int PRIMARY KEY)`, `GRANT SELECT ON t TO r` and `COMMENT ON TABLE t IS '...'` each lower to their own node, and each records its effect.

## Touches

- DML (`INSERT`, `UPDATE`, `DELETE`, `MERGE`) and DDL (`CREATE`, `ALTER`, `DROP`, `IF [NOT] EXISTS`)
- column and table constraints (`PRIMARY KEY`, `UNIQUE`, `NOT NULL`, `CHECK`, `REFERENCES`); today the column-level ones are dropped in `chronicle-ast/src/lower.rs`
- access statements (`GRANT`, `REVOKE`; D15) and descriptions (`COMMENT`; D17)
- statement effects recorded for core statements: read, write (target, feeds, kind), schema change, session change, none (D23)
- the core building-block shapes dialects lower to first: `QUALIFY` and `LATERAL` (D23)
- the `Extension` node with its clause and statement kinds, as shape only; 07 fills it from hooks. The relation-producing kind waits for the first dialect that declares one

## Done when

Tests first (conventions.md).

- each statement in the slice lowers to its node, with its effect tested by variant
- column-level `PRIMARY KEY`, `UNIQUE` and `NOT NULL` are kept (they feed constraints, M23)
- lowering every case of the ANSI and Postgres corpora still never panics
- `Visit` and `VisitMut` reach every new node

## Out of scope

- dialect lowering hooks (07); binding effects (M22-04); typing constraints (M23)

## Docs

- design.md, the structures (owned AST); `chronicle-ast` `//!` docs
