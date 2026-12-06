# M13-02 CREATE and ALTER guards, declared per dialect

Type: task
Status: open
Blocked by: chronicle-m13-lint/01

## Goal

Cover the rest of the rerun-safety set, firing only where the dialect has the guard.

## Slice

`CREATE TABLE x`, `ALTER TABLE ... ADD COLUMN c` and `DROP COLUMN c` without guards each warn with a fix in Postgres.

## Touches

- dialect declaration of supported `IF [NOT] EXISTS` / `OR REPLACE` forms
- lint rules

## Done when

Tests first (conventions.md).

- tests per statement form
- test: a dialect without `ADD COLUMN IF NOT EXISTS` gets no warning for it

## Out of scope

- the lint for statements that cannot run in a transaction (later idea)

## Docs

- roadmap.md
