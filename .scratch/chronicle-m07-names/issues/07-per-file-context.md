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
