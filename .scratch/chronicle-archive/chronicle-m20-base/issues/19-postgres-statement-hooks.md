# M20-19 Postgres statements with new first words

Type: task
Status: resolved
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

## Answer

`chronicle_dialects::postgres` is now a folder: one public hook type per construct, grouped by kind, with the EBNF at the top of each module.

| Module | Constructs |
|---|---|
| `queries` | `VALUES (..), (..)`, `TABLE t` (query terms) |
| `indexes` | `CREATE [UNIQUE] INDEX`, `DROP INDEX CONCURRENTLY`, `ALTER INDEX` |
| `routines` | `CREATE [OR REPLACE] FUNCTION`, `DROP FUNCTION`, `DO`, `CALL` |
| `triggers` | `CREATE [OR REPLACE] [CONSTRAINT] TRIGGER`, `DROP TRIGGER` |
| `sequences` | `CREATE SEQUENCE`, `ALTER SEQUENCE` |
| `objects` | `CREATE SCHEMA`, `EXTENSION`, `MATERIALIZED VIEW`, `TYPE`, `DOMAIN`; `COMMENT ON` |
| `access` | `GRANT`, `REVOKE`, `CREATE POLICY` (D15: roles are plain names) |
| `settings`, `transactions` | `SET`, `SHOW`; `BEGIN`, `COMMIT`, `ROLLBACK`, `SAVEPOINT` |
| `tables`, `explain` | `TRUNCATE`, `ANALYZE`, `COPY`; `EXPLAIN` |

A function's or `DO`'s body is one string that nothing reads. `EXPLAIN` and `COPY (..)` parse the statement they hold through `ansi`'s own hooks; an `EXPLAIN` never holds another. Tests are in `chronicle-dialects/tests/postgres/`: each statement by kind and span, a broken form of each, dispatch of the overlapping first words, and the errors of broken `UPDATE .. SET` and `INSERT .. VALUES`, pinned before the hooks were added.

**Parse rate** of the frozen corpus, before and after (23 December 2026):

| Source | Before | After | Statements | Rate | Newly accepted |
|---|---|---|---|---|---|
| Hatchet | 410 | 442 | 705 | 62.7% | 32 |
| Ory Kratos | 283 | 442 | 518 | 85.3% | 159 |
| Supabase Storage | 24 | 268 | 335 | 80.0% | 244 |
| pgwatch | 38 | 42 | 76 | 55.3% | 4 |
| GitLab | 25 | 211 | 311 | 67.8% | 186 |
| **Overall** | **780** | **1,405** | **1,945** | **72.2%** | **625** |

No accepted case fails. The upstream Postgres cases go from 20 to 81 of 207. Of the 540 frozen cases that still fail, only six are statements of this ticket: `CREATE INDEX` with `(name COLLATE "C")` (3), `(tokens[level])` (2) or `&` (1), all of them expressions (20).

**`TABLE` is reserved in Postgres**, so an unquoted `table` is no longer a name: of a table, column, alias, CTE, function or type, nor after a dot (`s.table`, `t.table`) or `AS`. Postgres itself allows the last two; Chronicle has no word that is reserved in some places only, and `LIMIT` already behaves the same.

**`DROP INDEX concurrently` no longer names an index.** As in Postgres, `CONCURRENTLY` there is always the option: alone it is an error, and `DROP INDEX concurrently CASCADE` parses without one, as dropping an index named `cascade`. The name must be quoted.

**Broken SQL can have a different second error.** After stray punctuation at a statement's start, the parse goes on at the next word that begins a statement, and the new first words are such words. So the rest of a broken `UPDATE`, `INSERT` or any text can be read as a statement and fail again. Pinned in `tests/postgres/recovery.rs`; avoiding it needs a parser change:

| Input | Before | Now |
|---|---|---|
| `SELECT 1; ) t SET a = 1, b = 2` | an error at `)` | a second at the last `=`: `SET a = 1, b` was read as a statement |
| `SELECT 1; ) INTO t VALUES (1) RETURNING a` | errors at `)` and at `1` | errors at `)` and at `RETURNING` |
| `SELECT 1; , comment text` | an error at `,` | a second at `text`: `COMMENT` needs `ON` |

Errors of broken `UPDATE .. SET` and `INSERT .. VALUES` without stray punctuation are as before. Where a query must start, the error now expects `SELECT`, `VALUES` or `TABLE`, and so do the examples where a statement must start. One broken `INSERT` fails later than before: in `INSERT INTO t (VALUES`, the bracket now holds a `VALUES` query.

**Standard forms, for 03 to move to `ansi` (D43):** `VALUES`, `TABLE t`, `GRANT`, `REVOKE`, `CREATE SCHEMA`, `CREATE SEQUENCE`, `ALTER SEQUENCE`, `CREATE FUNCTION`, `DROP FUNCTION`, `CALL`, `CREATE TRIGGER`, `DROP TRIGGER`, `CREATE TYPE .. AS (..)`, `CREATE DOMAIN`, `TRUNCATE TABLE`, `COMMIT`, `ROLLBACK`, `SAVEPOINT`, and of `SET`: `SET TRANSACTION`, `SET SESSION CHARACTERISTICS`, `SET CONSTRAINTS`, `SET ROLE`, `SET SESSION AUTHORIZATION`, `SET TIME ZONE`, `SET SCHEMA`, `SET NAMES`. Only the standard spelling moves: `IF NOT EXISTS`, `OR REPLACE`, `LANGUAGE plpgsql`, `AS $$..$$`, `COMMIT TRANSACTION` and the like stay here.

**No AST node yet (21):** every construct above. Each is lowered as `DialectSyntax`.

**Gaps for 20**, valid in Postgres and rejected here:

- `name.*` as an expression, as in `CREATE TRIGGER .. WHEN (OLD.* IS DISTINCT FROM NEW.*) ..`
- column aliases after a table in `FROM`: `(VALUES (1)) AS x (a)`, and the same after any subquery
- `timestamp without time zone`, which is how `pg_dump` writes the type, in a function's parameters, `RETURNS`, a cast or a column
- `COLLATE`, array subscripts and `&` inside an expression (the six `CREATE INDEX` cases above)
- `INSERT`, `UPDATE` and `DELETE` inside `WITH`, and so `EXPLAIN` of them

**Notes for 21:**

- `VALUES (DEFAULT)` as a query holds a column named `DEFAULT`, as `SELECT DEFAULT` does; Postgres rejects it after parsing
- where Postgres needs a string, any literal parses (`DO 1`, `COMMENT ON TABLE t IS 5`), because a hook cannot ask for a string
- `EXPLAIN CREATE TABLE` parses without `AS`
- an index key such as `a + b` parses without its brackets
- options can repeat or contradict each other (`COST 1 COST 2`)
- `CREATE CONSTRAINT TRIGGER` parses with `REFERENCING` and without `FOR EACH ROW`

**Left out:**

- `CREATE PROCEDURE`; a function's body written as SQL (`RETURN ..`, `BEGIN ATOMIC`); statements inside `CREATE SCHEMA`
- `START TRANSACTION`, `END`, `ABORT`, `RELEASE`, `PREPARE TRANSACTION`, `RESET`; `ALTER INDEX ALL IN TABLESPACE`
- `EXPLAIN` of the statements other than a query, `INSERT`, `UPDATE`, `DELETE`, `MERGE` and `CREATE TABLE`
- `COMMENT ON` an `OPERATOR` (also a class or family), `CAST`, `PUBLICATION`, `SUBSCRIPTION`, `ACCESS METHOD`, `LARGE OBJECT`, `TEXT SEARCH ..` or `TRANSFORM`
- `CALL p(a := 1)` (`a => 1` parses); `COPY BINARY t ..`; an unnamed parameter of type `interval day to second` or `national character`; `INITIALLY ..` before `DEFERRABLE` in a constraint trigger

**Left for hardening:**

- In `COMMENT ON` and `GRANT`, a missing name is called what it is only for a table, foreign table, column, schema or function. The other kinds have no `NamePosition` and are called a table: index, sequence, view, materialized view, type, domain, foreign data wrapper, server, extension, database, role, tablespace, language, collation, conversion, statistics, event trigger, parameter.
- An unclosed bracket in Postgres's own statements gives `UnclosedDelimiter`. `ansi`'s column lists, `VALUES` rows and some other brackets still give "expected `)`", also inside `EXPLAIN` and `COPY (..)`.
- `CREATE x`, `DROP x` and `ALTER x` list only `ansi`'s kinds of object in their error.
