# M13-05 Missing partition or clustering filter

Type: task
Status: open
Blocked by: chronicle-m13-lint/01, chronicle-m07-names/12, chronicle-m07-names/15

## Goal

A query that reads a partitioned table without filtering on its partition key scans every partition. This needs no statistics: partitioning is a table property from DDL (decisions.md, 13 December 2026, D16). A habits rule in `chronicle-lint`, on top of the core (D22).

## Slice

A table declared with a partition key is read by `SELECT ... FROM events` with no `WHERE` on that key: one warning at the `FROM` item, naming the key. With a filter on the key, no warning.

## Touches

- core (M7-12): partitioning and clustering keys as relation properties; this ticket only reads them through public API
- dialect syntax: the dialect spelling that declares the key (Postgres `PARTITION BY` first) lowers to that property through a dialect hook (M7-15); it is not ANSI SQL
- the rule: which filter applies to which table comes from the semantic model's column derivation (which columns only filter, D21), not from the relational IR

## Done when

Tests first (conventions.md).

- test: warning kind and span at the `FROM` item; none with a filter on the key
- test: a table whose partitioning is `Unknown` gives no warning (unknown is not wrong)
- test: the rule obeys `--allow` / `--deny` (M7-10)

## Out of scope

- scan-size estimates (statistics crate, M12-02)
- deciding whether a filter actually prunes partitions (an engine's planner decides that)

## Docs

- roadmap.md editor and lint
