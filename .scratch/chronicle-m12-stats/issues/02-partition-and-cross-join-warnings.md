# M12-02 Partition filter, cross join and scan estimate

Type: task
Status: open
Blocked by: chronicle-m12-stats/01

## Goal

Round out the statistics checks named in the aims.

## Slice

A query on a partitioned table without a partition filter warns; a cross join of two large tables warns; the CLI can show a scan estimate.

## Touches

- catalog partition and clustering metadata
- checks over the relational summary

## Done when

Tests first (conventions.md).

- one test per warning, by kind and span
- unknown metadata gives no warning

## Docs

- roadmap.md
