# M13-01 chronicle-lint and DROP without IF EXISTS

Type: task
Status: open
Blocked by: chronicle-m07-names/08

## Goal

Start the lint framework with the most common rerun failure.

## Slice

A file with `DROP TABLE staging;` gets one warning at the statement with a suggested fix; the CLI shows it.

## Touches

- new crate `chronicle-lint`: rule trait over CST and owned AST, warnings as diagnostics with fixes
- `chronicle-cli` runs lints in `--project`

## Done when

Tests first (conventions.md).

- test: warning kind and span
- test: applying the fix gives `DROP TABLE IF EXISTS staging;` and the warning disappears
- `DROP TABLE/VIEW/INDEX/SCHEMA` covered

## Out of scope

- CREATE and ALTER guards (02)
- the SQL:2023 reserved-word lint

## Docs

- README.md crates table
