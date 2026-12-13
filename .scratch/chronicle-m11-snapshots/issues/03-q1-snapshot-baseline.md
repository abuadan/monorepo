# M11-03 Q1: can a snapshot be a migration baseline?

Type: research
Status: open

## Goal

Many projects do not replay migrations from empty (Flyway baseline, squashed history, Rails `structure.sql`). Answer the investigation list in roadmap.md Q1.

## Slice

A written answer: which tools record the applied version inside a dump (Rails, Flyway, Django, Alembic, golang-migrate); whether `--baseline` and `--snapshot` should be one flag; behaviour on edited old migrations; effect on drift; which dialects need it.

## Touches

- roadmap.md Q1
- decisions.md

## Done when

A research ticket: it ends with a written answer, not tests (conventions.md).

- each usage example in Q1 has an agreed behaviour or is rejected with a reason
- the result is recorded in decisions.md

## Out of scope

- implementing the baseline (a new ticket if accepted)

## Docs

- roadmap.md
- decisions.md
