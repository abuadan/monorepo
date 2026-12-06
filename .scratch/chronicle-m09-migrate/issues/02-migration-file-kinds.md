# M9-02 Flyway, golang-migrate and dbmate file kinds

Type: task
Status: open
Blocked by: chronicle-m09-migrate/01

## Goal

Real repositories use migration tools with their own naming. Recognise them so ordering and replay are right.

## Slice

Flyway `V`/`R`/`U`, golang-migrate `.up.sql`/`.down.sql` and dbmate `-- migrate:up`/`-- migrate:down` folders all replay correctly.

## Touches

- file classification
- repeatable migrations after versioned ones, in name order
- `CREATE OR REPLACE` as `SchemaChange::Replace`; plain `CREATE` of an existing object is an error

## Done when

Tests first (conventions.md).

- fixture per tool
- test: down and undo files are outside the forward sequence
- test: `V1` creates a view and `R__` replaces it with no conflict

## Out of scope

- Rails, Alembic, Django (not planned)

## Docs

- roadmap.md
