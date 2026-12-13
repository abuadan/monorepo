# M13-01 chronicle-lint and DROP without IF EXISTS

Type: task
Status: open
Blocked by: chronicle-m07-names/08, chronicle-m07-names/10

## Goal

Start the lint framework with the most common rerun failure.

## Slice

A file with `DROP TABLE staging;` gets one warning at the statement with a suggested fix; the CLI shows it.

## Touches

- new crate `chronicle-lint` on top of the core: habits rules implementing the core rule trait (M7-10) over the CST and owned AST, findings with fixes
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
