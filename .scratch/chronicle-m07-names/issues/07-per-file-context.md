# M7-07 Per-file context: search_path and temp tables

Type: task
Status: open
Blocked by: chronicle-m07-names/02

## Goal

Inside one file statements run top to bottom (decided). `SET search_path` and temporary tables change what names mean, in both the catalog and reference passes.

## Slice

`SET search_path = analytics; CREATE VIEW v ...` registers `analytics.v` for other files; a temp table in one file shadows a permanent table only in that file.

## Touches

- per-file statement context carried through passes 2 and 3
- dialect default schema (`public` for Postgres)

## Notes

- The session's schema (and catalog) should be stated, never guessed. M7-01 fills a missing schema from the dialect's static default (Postgres `public`, Snowflake `PUBLIC`, SQLite `main`) and says so in the unknown-table error ("`orders` was read as `PUBLIC.ORDERS`"). Hand-written unqualified SQL run in a session whose schema is set (`USE SCHEMA marts`, a connection default, or a dbt model that names a table without `ref`/`source`) resolves against that schema instead, which makes the static fill wrong. Generated dbt SQL is unaffected: `ref`/`source` compile to fully qualified names. Add an explicit way to name it: a CLI option such as `--default-schema marts` / `--default-catalog analytics` (later a project config file), applied the same way as `SET search_path` / `USE`. Decided 12 December 2026 (user): keep the static defaults explicit rather than dropping them.

## Done when

Tests first (conventions.md).

- test: unqualified names before any `SET` use the default schema
- test: `analytics.v` visible from another file
- test: temp table shadowing is local to its file
- test: `CREATE TEMP TABLE x; SELECT FROM x; DROP TABLE x;` is clean

## Out of scope

- `USE db` for other dialects
- Snowflake `TRANSIENT` (chronicle-later)

## Docs

- roadmap.md
