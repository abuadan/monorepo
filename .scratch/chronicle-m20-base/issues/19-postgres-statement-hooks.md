# M20-19 Postgres statements with new first words

Type: task
Status: open
Blocked by: none (10, 11, 16 and 18 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`, `chronicle-archive/chronicle-m20-base/issues/11-engine-places-and-building-blocks.md`, `chronicle-archive/chronicle-m20-base/issues/16-harden-hooks.md`, `chronicle-archive/chronicle-m20-base/issues/18-frozen-postgres-corpus.md`)

## Goal

Most of what real Postgres files hold beyond queries are statements the `ansi` dialect lacks today. All but two need only the statement place, which 02 built; `VALUES` and `TABLE t` need the query-term place, which 11 built. Split from 07 on 14 December 2026.

## Slice

`SET`, `CREATE SEQUENCE`, `CREATE INDEX`, `CREATE FUNCTION` (the body kept as one unchecked unit for now; checking SQL bodies, D80, is in the later spec), `COMMENT ON`, `GRANT` and `REVOKE`, `CREATE POLICY` (D15), `CREATE SCHEMA`, `CREATE MATERIALIZED VIEW`, `TRUNCATE` and transaction control (`BEGIN`, `COMMIT`, `ROLLBACK`, `SAVEPOINT`) parse with `--dialect postgres` through Postgres statement hooks. `VALUES (1), (2)` and `TABLE t` parse wherever a query does, through query-term hooks.

## Touches

- `VALUES` and `TABLE t`: query-term hooks. A query term must begin with a reserved word (`QueryTermNotReserved`). `VALUES` cannot be a name today; `TABLE` can (`SELECT table FROM t` parses), though Postgres reserves it, so reserve it for Postgres first
- many of these are standard SQL (`GRANT`, `REVOKE`, `CREATE SCHEMA`, `CREATE SEQUENCE`, `CREATE FUNCTION`, `TRUNCATE`, `COMMIT`, `ROLLBACK`, `SAVEPOINT`, `VALUES`, `TABLE t`). They are built here so that this ticket need not wait for 12; list them in the Answer, because 03 moves their standard spellings to `ansi` (D43). If 03 has landed first, build them in `ansi`
- `chronicle-dialects/src/postgres.rs`: one statement hook per construct; the statements in the Slice, plus what the frozen corpus (18) shows is needed (`COPY`, `CALL`, `DO`, `EXPLAIN`, `CREATE TRIGGER`, `CREATE TYPE`, `CREATE DOMAIN` are the likely ones); the exact list is this ticket's first output
- for each hook whose first words overlap a core form (for example `CREATE INDEX` beside `CREATE TABLE`), a test of dispatch by longest match (`chronicle-parser`'s `choose`), which 02 never tested
- lowering is 21: until then each construct is counted as `DialectSyntax`

## Done when

Tests first (conventions.md).

- each listed statement parses through its hook, tested by kind and span
- `VALUES (1)` and `TABLE t` parse at the top level, in `FROM (..) x` and on either side of `UNION`; `INSERT INTO t VALUES (1)` parses as before
- each overlapping first-word pair has a dispatch test
- the frozen corpus's parse rate, overall and per source, is recorded in this ticket's Answer, and no accepted-list case regresses

## Out of scope

- `ALTER TABLE` forms that extend the core statement, clauses and expressions (20); lowering (21)
- `SELECT pg_catalog.set_config(...)`: a function call in a query, not a statement

## Docs

- design.md "Where the code is today"
