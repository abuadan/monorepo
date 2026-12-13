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

- **Decided 12 December 2026 (user), replacing the optional flag above:** the environment is always stated. Whatever the catalog's source (project files, a snapshot, a connector), the user says which environment is being queried (database/project/workspace and schema/dataset, as many levels as the dialect's `name_parts`), and once a catalog is read or a project is checked, every relation and every reference is fully qualified. No stored key keeps a level "left to the session"; a reference's missing levels are filled from the stated environment (then changed by `SET search_path` / `USE` in file order). This removes "can't verify" lookups that depend on the session (roadmap gap); only a catalog that does not list its relations can still leave a lookup unknown. Decided with it (user, 12 December):
  - The dialects' static default schemas (Postgres `public`, Snowflake `PUBLIC`, SQLite `main`) are no longer used to fill names; filling from them is guessing. Remove `default_schema` from resolution (and the "was read as" note that reports it); a missing environment is reported instead.
  - `--project` takes required options naming the environment, one per level the dialect has (database/project and schema/dataset); when one is missing the CLI stops before checking and says which it needs. A config file naming all options comes later.
  - One project may use several schemas, one per domain (`finance`, `marketing`, ...), so a single environment for the whole project is not enough: there must be a way to say which environment applies where (per folder or per file, later in the config file), as well as `USE` / `SET search_path` inside a file. Design this in the M7-07 plan.

- **Open (user question, 13 December 2026): projects that read other projects.** A project can build on tables other projects define: `prod-looker` creates a final table from `prod-analytics` and `prod-machinelearning`, so checking `prod-looker` alone reports their tables as unknown. Proposal, not decided: since every key is fully qualified once the environment is stated, tables from several projects cannot collide and can share one catalog. Let `--project` be given more than once, each with its own environment; every project's definitions go into the catalog, but only the projects being checked report errors (`prod-looker` checked, the other two only supply tables). A project whose files are not at hand is supplied by a snapshot (M11) or a connector (M15) behind the same `Catalog` trait. This is not the "compared, not stacked" rule for sources: that rule is about several descriptions of the same environment, which can disagree; different projects do not overlap. To decide: the CLI shape (repeated `--project`, a separate option for projects that only supply tables, or the config file), and what happens when two sources define the same fully qualified key.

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
