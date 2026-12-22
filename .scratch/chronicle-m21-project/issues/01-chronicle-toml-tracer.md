# M21-01 `chronicle.toml` tracer: one environment, one engine

Type: task
Status: open
Blocked by: none (01 and 05 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/01-rename-standard-to-ansi.md`, `chronicle-archive/chronicle-m20-base/issues/05-source-set-and-mapped-spans.md`)

## Goal

Thread the thinnest path from a project description to checked files (D52, D46): one environment, one engine, one folder rule. Every later M21 ticket widens it.

## Slice

A folder holds `chronicle.toml` and `models/*.sql`:

```toml
[project]
name = "shop"

[[files]]
path = "models/**"
engine = "warehouse"

[env.dev.engines.warehouse]
dialect = "postgres"
version = "16"
database = "shop_dev"
search_path = ["analytics"]
```

`chronicle --env dev`, run in that folder or below it, parses every file under `models/` with the Postgres dialect and reports each file's syntax errors and unknown tables as `chronicle project` does today for one file, then a summary over all files.

## Touches

- `chronicle-cli`: find `chronicle.toml` from the working directory upwards, as Cargo finds `Cargo.toml`; `--env NAME`; walk the files a rule matches through the disk source set (M20-05)
- reading `chronicle.toml` with `toml` and `serde` (approved, D52; add them to the workspace dependencies here): `[project]`, `[[files]]` with `path` and `engine`, `[env.NAME.engines.NAME]` with `dialect`, `version`, `database` or `catalog`, `search_path`; unknown keys are errors, so a typo is never silently ignored
- errors in `chronicle.toml` carry spans into the file and render like any diagnostic (R8); the file holds no credentials, and a key that looks like a secret (`password`) is an error naming the rule (D46)
- parse files in parallel with `rayon` (approved, D84; add it to the workspace dependencies here too)
- which crate owns reading the description: a row in design.md's crate map first (D27); the CLI only calls it

## Done when

Tests first (conventions.md).

- the slice above reports the same findings as running `chronicle project` on each file, and the same findings for any file order
- a misspelt key (`serch_path`) is an error at its line in `chronicle.toml`, with "did you mean `search_path`"
- an environment that names an unknown dialect is an error listing the built-in dialects
- with no `chronicle.toml` found, `chronicle --env dev` stops with an error saying where it looked

## Out of scope

- several rules or engines (02), context layers (03), default environment (04), upstream projects (M22-13)
- sources, data groups, placeholders and rule keys: read as errors until the ticket that uses them adds them (M24, M27, M28; rule levels with M22-12)

## Docs

- design.md crate map (the row for reading the description), README.md (Today)
