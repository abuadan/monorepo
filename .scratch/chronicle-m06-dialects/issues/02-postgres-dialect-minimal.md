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
- `chronicle-lexer` (a dollar-quoting option; see Notes)
- conformance fixtures

## Notes

- **Dollar quoting is not a dialect choice yet** (found 12 December 2026). The scanner reads `$tag$...$tag$` as a string in every dialect (`chronicle-lexer/src/scanner.rs`, the `b'$'` arm calling `dollar_delimiter`); no `LexicalConfig` option gates it, so `$a$x$a$` is a string even in `standard`. Add an option, have the scanner check it before producing a `Quoting::Dollar` candidate, and declare it in `postgres.rs`. Snowflake has `$$...$$` strings too, so `snowflake.rs` declares it as well; `standard` and `sqlite` do not. Test first: the same source lexes as a string under `postgres` and not under `standard`.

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
