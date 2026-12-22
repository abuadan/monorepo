# M20-19 Postgres statements with new first words

Type: task
Status: open
Blocked by: chronicle-m20-base/16, chronicle-m20-base/18 (10 and 16 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`, `chronicle-archive/chronicle-m20-base/issues/16-harden-hooks.md`)

## Goal

Most of what real Postgres files hold beyond queries are statements ANSI lacks (D43). These need only the statement place, which 02 built, so they can land before the other places exist. Split from 07 on 14 December 2026.

## Slice

`SET`, `CREATE SEQUENCE`, `CREATE INDEX`, `CREATE FUNCTION` (the body as one unchecked unit, D80), `COMMENT ON` and `GRANT` parse with `--dialect postgres` through Postgres statement hooks.

## Touches

- `chronicle-dialects/src/postgres.rs`: one statement hook per construct; the exact list comes from the frozen corpus (18) and is this ticket's first output
- for each hook whose first words overlap a core form (for example `CREATE INDEX` beside `CREATE TABLE`), a test of dispatch by longest match (`chronicle-parser`'s `choose`), which 02 never tested
- lowering is 21: until then each construct is counted as `DialectSyntax`

## Done when

Tests first (conventions.md).

- each listed statement parses through its hook, tested by kind and span
- each overlapping first-word pair has a dispatch test
- the frozen corpus's parse rate, overall and per source, is recorded in this ticket's Answer, and no accepted-list case regresses

## Out of scope

- `ALTER TABLE` forms that extend the core statement, clauses and expressions (20); lowering (21)
- `SELECT pg_catalog.set_config(...)`: a function call in a query, not a statement

## Docs

- design.md "Where the code is today"
