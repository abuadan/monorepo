# M22-01 Research: what a dbt build leaves in `target/run/`

Type: research
Status: open

## Goal

dbt projects are checked through `target/run/`, the statements `dbt run` or `dbt build` executed (D58). Confirm against real builds that this gives Chronicle what it needs, and find where it does not. M22's done-when uses a dbt project, so this comes first.

## Claims to verify

D58 rests on three claims about dbt. Each is confirmed or refuted from real builds:

1. Models arrive in `target/run/` as definitions (`create view ... as (select ...)`, `create table ... as (...)`), including through temporary relations: a table model may be built as `<model>__dbt_tmp` and renamed into place, so what Chronicle must see is the final relation's definition, not the temporary one's.
2. Incremental models arrive as writes (`merge into`, `insert into ... select`) on later runs.
3. `target/run/` is written by both `dbt run` and `dbt build`.

## Questions

- What `target/run/` holds for each materialisation: view, table, incremental (first run and later runs), ephemeral, snapshot, seed.
- Incremental models: on later runs dbt writes `merge into` or `insert into ... select` instead of `create`. Is the table's definition then missing, and how does Chronicle learn it (an earlier full build, generated declarations, D29)?
- `on_schema_change`: does dbt write `alter table` into `target/run/`? If so, D89's "schema change in a project file" finding would flag dbt's own statements; propose how a folder rule or header avoids that.
- Is `target/run/` complete after `dbt build --select ...`, or does it hold only the models that ran?
- Other generated statements that would give false findings: tests, hooks, grants.
- Which statements tell a model's materialisation, for D67 (`Unknown` unless asserted).

## Done when

- a write-up under `## Answer`, from builds of at least one real open-source dbt project on Postgres, listing each case and what Chronicle should do
- D58 and D67 confirmed, or a proposed change put to the user before decisions.md changes
- this ticket picks its own project (M20-18's corpus holds no dbt source: none of the public projects checked commits its compiled SQL); it is added as a fixture (or a reduced copy of it) for M22's done-when, with its licence checked

## Out of scope

- reading Jinja or dbt project files directly (later, a dbt adapter)
