# M9-04 chronicle-migrate binary

Type: task
Status: open
Blocked by: chronicle-m09-migrate/02, chronicle-m06-dialects/01

## Goal

Migrations-only repositories need a small binary that does only what the crate does.

## Slice

`chronicle-migrate --dialect postgres --migrations db/migration` exits non-zero on a breaking migration.

## Touches

- binary target in `chronicle-migrate`; built-in dialects only, no `--custom`

## Done when

Tests first (conventions.md).

- CLI test on the fixture
- test: unknown dialect error lists built-ins

## Out of scope

- custom dialects (use `chronicle --custom` or `chronicle_cli::run`)

## Docs

- README.md using it
