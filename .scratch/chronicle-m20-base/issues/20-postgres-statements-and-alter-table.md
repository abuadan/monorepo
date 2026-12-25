# M20-20 Postgres statements and `ALTER TABLE` forms

Type: task
Status: open
Blocked by: chronicle-m20-base/03 (18 and 31 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/18-frozen-postgres-corpus.md`, `chronicle-archive/chronicle-m20-base/issues/31-not-supported-yet.md`)

## Goal

Postgres syntax inside the core statements parses through hooks at the places 11 built (D90). Split from 07 on 14 December 2026; its queries and expressions were split into 32 on 23 December 2026.

The frozen corpus was measured on 23 December 2026: each missing construct was replaced with one that parses, and the statement parsed again. All 540 rejected cases failed before that and 539 parsed after it. A case may need several, so the numbers of cases overlap. The present list of 20 alone would give 77.9%; with foreign key actions, `WITH` before a write, `ALTER COLUMN`, `IF [NOT] EXISTS`, `FOR UPDATE`, function calls in `FROM`, `FILTER` and `LATERAL` it is 95.3%.

## Slice

These parse with `--dialect postgres` (the number of rejected cases that need each, where one was counted):

- `ON CONFLICT` (79), and `RETURNING *` (`RETURNING` with expressions already parses)
- `INSERT`, `UPDATE` and `DELETE` inside `WITH` (64), and `WITH` before them (85)
- `ALTER TABLE ONLY` (92) and `OWNER TO`
- `ON DELETE` and `ON UPDATE` actions of a foreign key (86)
- `ALTER COLUMN` with `SET` or `DROP`, for `NOT NULL` and `DEFAULT` (56)
- `IF [NOT] EXISTS` on a column or constraint of `ALTER TABLE` (38)
- the small ones: `ATTACH PARTITION` (7), `ROW LEVEL SECURITY` (6), a `JOIN` in `UPDATE .. FROM` and `DELETE .. USING` (6), `INSERT INTO t AS a` (5), `RETURNING a AS b` (5), `DROP CONSTRAINT` (4), `VALIDATE CONSTRAINT` (3), `PARTITION BY` (3), `NOT VALID` (2), generated columns (2), `ON COMMIT` (1), `INCLUDE` (1)

## Touches

- `chronicle-dialects/src/postgres/` (a folder since 19, one module per kind of construct; its words are in `words.rs`)
- `INSERT`, `ALTER TABLE`, `CREATE TABLE` and `SELECT` are Postgres's own hooks, over the shared parsing functions and the same core kinds (D74)
- each construct leaves the dialect's list of what is not supported yet in the same change (D93)
- lowering is 21: until then each construct is counted as `DialectSyntax`

## Done when

Tests first (conventions.md).

- each listed construct parses through its hook or table entry, tested by kind and span
- the frozen corpus's parse rate, overall and per source, is recorded in this ticket's Answer, and no accepted-list case regresses

## Out of scope

- statements with new first words (19; its Answer lists what it left out); queries and expressions (32); lowering (21)

## Docs

- design.md "Where the code is today"

## Comments

- 23 December 2026 (30's Answer): the entries under M20-20 in `chronicle-dialects/tests/lists/postgres_accepted_wrongly.sql` are fixed here; also `CREATE TABLE t (LIKE u)` and an index key such as `current_date`. One existing test has a constraint trigger without `FOR EACH ROW`.
