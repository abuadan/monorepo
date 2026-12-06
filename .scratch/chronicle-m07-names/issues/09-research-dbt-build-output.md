# M7-09 Research: what a dbt build leaves in `target/run/`

Type: research
Status: open

## Goal

dbt projects are checked by pointing `--project` at `target/run/` after a build (decisions.md, 6 December 2026). Confirm against real builds that this gives Chronicle what it needs, and find where it does not.

## Questions

- What `target/run/` holds for each materialization: view, table, incremental (first run and later runs), ephemeral, snapshot, seed.
- Incremental models: on later runs dbt is expected to write `merge into` or `insert into ... select` instead of `create`. Is the table's definition then missing, and how should Chronicle learn it (an earlier full build, a snapshot, a connector)?
- `on_schema_change`: does dbt write `alter table` statements into `target/run/`? If so, M9-03's "schema change in a project file" finding would flag dbt's own statements.
- Whether `target/run/` is complete after `dbt build` with selectors (`--select`), or only holds the models that ran.
- Other generated statements that would produce false findings (tests, hooks, grants, temp relations such as `__dbt_tmp`).

## Done when

- a short write-up in this ticket under `## Answer`, from builds of at least one real open-source dbt project on Postgres, listing each case and what Chronicle should do
- the dbt entry in decisions.md is confirmed or corrected, and follow-up tickets are opened for anything Chronicle must change

## Out of scope

- reading Jinja or dbt sources directly (chronicle-later)

## Docs

- decisions.md
