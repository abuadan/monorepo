# M9-01 Ordered replay, end to end

Type: task
Status: open
Blocked by: chronicle-m07-names/05, chronicle-m07-names/07, chronicle-m07-names/08

## Goal

Migrations are ordered, models are not. Build the temporary running state and the ordered `SchemaChange` output on the roadmap fixture.

## Slice

`chronicle --dialect postgres --migrations migrations/` on 2024/001 (create `orders` with `amount`), 2024/002 (view reading `orders.amount`), 2025/007 (drop `amount`) flags only the drop, with a label at 002's view.

## Touches

- new crate `chronicle-migrate`: version ordering (`V2` before `V10`, `2024/` before `2025/`), running state from catalog types
- `SchemaChange` alter, drop and rename (**Open, grooming item 6:** M7-02 also needs `Drop` for in-file ordering; which ticket owns it is not settled)
- `chronicle-cli --migrations`

## Notes

- Ordering rule: roadmap.md migrations ("by version, not by spelling", then top to bottom within a file). Mixed naming schemes in one directory are left to M9-02.
- A drop breaking an earlier view relies on M7-05: a view's columns come from binding its query, so its column references are known; this ticket checks those references at the drop.

## Done when

Tests first (conventions.md).

- test: version ordering cases
- test: 002 is valid at its step
- test: the drop in 007 is flagged as breaking 002's view
- output: an ordered list of `SchemaChange` values with file, span and sequence position

## Out of scope

- file kinds (02)
- combined run with models (03)

## Docs

- README.md crates table
- roadmap.md

## Note (12 December 2026): where a migration runs

Migration SQL rarely says where it runs: `CREATE TABLE orders` lands in whatever database and schema the migration tool's connection points at (Flyway `defaultSchema`/`schemas`, Liquibase `defaultSchemaName`, Alembic's connection URL and `search_path`, a framework's database settings). The same migration set is usually applied to several environments (dev, staging, prod). Following the user's decision that the environment is always stated (decisions.md, M7-07): `--migrations PATH` needs its own stated environment, separate from `--project`'s, since migrations often build one schema (`raw`) that models read from another. A migration set is checked against one stated environment at a time. Unqualified names take it; fully qualified ones keep their own levels. **Open (grooming items 3 and 6):** the migrations environment, which ticket owns `SchemaChange` drop (M7-02 also claims it), and whether `SET search_path`/`USE` inside one migration carries into the next (depends on the tool's session per migration), and reading the tool's own config to fill the environment (comes with config files).
