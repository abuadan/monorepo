# M7-01 Unknown table, end to end

Type: task
Status: open
Blocked by: chronicle-m05-simplify/05, chronicle-m06-dialects/02

## Goal

Thread the thinnest possible path through every new layer: owned AST, catalog, binder, project CLI. Every later M7 ticket widens this path rather than building a layer in isolation.

## Slice

`chronicle --dialect postgres --project f.sql` where `f.sql` holds `CREATE TABLE orders (...); SELECT * FROM order_lines;` reports `UnknownTable` at `order_lines`, with exit code 1; `FROM orders` reports nothing.

## Touches

- owned AST: decide `chronicle-ast::owned` vs new `chronicle-hir` (record in decisions.md); `Statement`, `CreateTable`, `Query`/`Select` with `FROM` a single `ObjectName`; `Ident { value, quoted }`; spans beside values, equality and hashing ignore spans; lowering never fails (`Statement::Error(span)`)
- new crate `chronicle-catalog`: `Catalog` trait, `Lookup::{Found, NotFound, Unknown(reason)}`, `RelationInfo`, `SchemaChange::Create` from owned-AST DDL; no I/O
- binder: table references only, dialect name folding (Postgres lower, quoted names exact)
- `chronicle-cli`: `--project PATH|"SQL"` for a single file or quoted SQL

## Needs scoping

- How the binder records what it resolved. When it resolves `FROM orders`, it records "this reference points at that `CREATE TABLE`". roadmap.md (catalog and binder) calls the store for these links an arena with typed ids, but says nothing about its shape, and later work adds to it: columns and CTEs (M7-03, M7-04), types (M8), lineage (M10), go-to-definition (M14). To scope: what the store holds, how a definition and a reference are identified, and whether this ticket creates it for tables only.

## Done when

Tests first (conventions.md).

- owned AST test: two `SELECT * FROM t` lowered from differently spaced source are equal
- lowering test: a syntax-error statement lowers to `Statement::Error` without panic
- catalog test: `Lookup` returns `NotFound` against complete metadata and `Unknown` when the catalog says so
- binder test: `UnknownTable` kind and span asserted (R11); suggestion names only in-scope tables
- CLI test on the fixture: one diagnostic, exit 1; `FROM ORDERS` resolves (folding)

## Out of scope

- multiple files (02)
- columns (03)
- CTEs (04)

## Docs

- decisions.md: AST crate choice
- README.md status and using it
