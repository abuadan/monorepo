# M21-04 One environment per run

Type: task
Status: open
Blocked by: chronicle-m21-project/01, chronicle-m21-project/03

## Goal

A run checks against exactly one environment, and every finding says which (D49).

## Slice

`chronicle.toml` declares `dev` and `prod` and `default_env = "dev"`. `chronicle` checks against `dev`; `chronicle --env prod` against `prod`. Without `default_env`, `chronicle` stops before checking and lists the environments.

## Touches

- `[project] default_env`; `--env` overrides it
- an unknown `--env` name is an error with "did you mean" over the declared environments
- every finding carries its environment; the text output names it once in the summary line and in each finding's header when it differs from the run's (it never does in one run, but the field is there for M25's formats and M29's comparisons)

## Done when

Tests first (conventions.md).

- the slice's three runs behave as described, and `dev` and `prod` with different `database` values give different fully qualified keys in their findings
- `--env prdo` is an error suggesting `prod`
- the summary line reads `checked N file(s) against env dev: ...`

## Out of scope

- switching environments in the language server (M30)

## Docs

- README.md (How a project will be checked)
