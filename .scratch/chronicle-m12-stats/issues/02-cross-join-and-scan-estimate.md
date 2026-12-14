# M12-02 Cross join and scan estimate

Type: task
Status: open
Blocked by: chronicle-m12-stats/01

## Goal

Round out the statistics checks.

## Slice

A cross join of two large tables warns; the CLI can show a scan estimate.

## Touches

- checks over the relational IR in the statistics crate
- "large" is a rule setting: a row-count threshold per input of a cross join, with a default chosen and justified in this ticket; unknown row counts never count as large
- the CLI option that shows a scan estimate is named here; the statistics input format is grooming item 5

## Done when

Tests first (conventions.md).

- one test per warning, by kind and span
- unknown statistics give no warning

## Out of scope

- the missing-partition-filter rule, which needs no statistics: a habits rule (M13, decisions.md D16, D22)

## Docs

- roadmap.md statistics
