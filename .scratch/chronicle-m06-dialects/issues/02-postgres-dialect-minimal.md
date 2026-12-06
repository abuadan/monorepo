# M6-02 Minimal postgres.rs

Type: task
Status: open
Blocked by: chronicle-m06-dialects/01

## Goal

Postgres is the first target for models and migrations. Add only what the M7 to M13 slices need so they are not blocked on the full hook rewrite.

## Slice

`chronicle-cli --check models/ --dialect postgres` parses the orders/revenue fixtures and common Postgres DDL.

## Touches

- `chronicle-dialects/src/postgres.rs`
- conformance fixtures

## Done when

Tests first (conventions.md).

- conformance harness passes for `postgres` with fixtures for: lowercase name folding declared, `::` cast, `$n` parameters, `CREATE TABLE` with Postgres types, `DROP ... IF EXISTS`, `CREATE OR REPLACE VIEW`
- the dialect records `Fold::Lower` for unquoted names (used by M7 binding)

## Out of scope

- pg_dump specifics (M11-01)
- functions (M8-03)
- procedural bodies

## Docs

- roadmap.md M6
