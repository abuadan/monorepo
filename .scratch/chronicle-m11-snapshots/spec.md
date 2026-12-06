# M11 Snapshots and drift

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

A schema dump of the live database is compared with migrations and project definitions; disagreements are reported as drift.

## What a user can do when it is done

`chronicle --dialect postgres --migrations migrations/ --snapshot prod_schema.sql --project models/` reports drift and treats drifted columns as unknown.

## Done when

- a real schema-only `pg_dump` loads with no findings
- drift is its own finding naming the sources
- Q1 (baseline) has a recorded decision

## Notes

How a snapshot is passed on the command line (`--snapshot` is a placeholder) is settled in 01.

Detailed design: `roadmap.md (catalog section, open question Q1)`.

## Tickets

- [M11-01 pg_dump snapshot reader](issues/01-pg-dump-reader.md)
- [M11-02 Drift between sources](issues/02-drift.md)
- [M11-03 Q1: can a snapshot be a migration baseline?](issues/03-q1-snapshot-baseline.md)
