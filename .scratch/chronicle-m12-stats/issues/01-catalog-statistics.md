# M12-01 Statistics crate and skewed-join warning

Type: task
Status: open
Blocked by: chronicle-m07-names/10, chronicle-m10-lineage/01

## Goal

Prove the statistics crate on top of the core with one warning before any connector exists (decisions.md, 13 December 2026, D16).

## Slice

A join on a key whose value-frequency skew exceeds a threshold gets one warning at the join condition.

## Touches

- new crate on top (for example `chronicle-stats`), using only public API: statistics as D10 facts with provenance and freshness
- aggregates only: row count, null fraction, distinct-count estimate, frequency of the most common values, never the values (conventions R16)
- a statistics fixture (format open, grooming item 5)
- a rule over the relational IR, reported through the core checks mechanism (M7-10)

## Done when

Tests first (conventions.md).

- test: one warning, correct span
- test: no statistics means no warning

## Out of scope

- other checks (02)
- connectors (M15)

## Docs

- roadmap.md statistics
