# M12-01 Statistics in the catalog and skewed-join warning

Type: task
Status: open
Blocked by: chronicle-m10-lineage/01, chronicle-m10-lineage/04

## Goal

Statistics are part of the catalog aim; prove the model with one warning before connectors exist.

## Slice

A join on a key whose value-frequency skew exceeds a threshold gets one warning at the join condition.

## Touches

- catalog statistics: row count, null fraction, distinct-count estimate, key skew; aggregates only, never row values
- a statistics fixture in the manifest format (M10-04), read into the catalog
- a check over the relational summary

## Done when

Tests first (conventions.md).

- test: one warning, correct span
- test: no statistics means no warning

## Out of scope

- other checks (02)
- connectors (M15)

## Docs

- roadmap.md
