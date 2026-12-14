# M13-02 CREATE and ALTER guards, declared per dialect

Type: task
Status: open
Blocked by: chronicle-m13-lint/01, chronicle-m06-dialects/03

## Goal

Cover the rest of the rerun-safety set, firing only where the dialect has the guard.

## Slice

`CREATE TABLE x`, `ALTER TABLE ... ADD COLUMN c` and `DROP COLUMN c` without guards each warn with a fix in Postgres.

## Touches

- dialect declaration of supported `IF [NOT] EXISTS` / `OR REPLACE` forms
- parser support (checked 14 December 2026, `standard` and `postgres` alike): `DROP INDEX/SCHEMA IF EXISTS` and `CREATE VIEW IF NOT EXISTS` parse; `ALTER TABLE ... ADD [COLUMN] IF NOT EXISTS`, `CREATE INDEX` and `CREATE SCHEMA` do not. The missing Postgres forms are added here as Postgres syntax hooks (M6-03), not in the ANSI grammar: the guards are dialect syntax
- the guards the ANSI grammar accepts today move out of it into each dialect's declaration (known gap in roadmap.md, checked against the standard on 14 December 2026)
- lint rules

## Done when

Tests first (conventions.md).

- tests per statement form
- test: a dialect without `ADD COLUMN IF NOT EXISTS` gets no warning for it
- test: under the ANSI dialect, `DROP TABLE IF EXISTS t` is a syntax error

## Out of scope

- the lint for statements that cannot run in a transaction (later idea)

## Docs

- roadmap.md
