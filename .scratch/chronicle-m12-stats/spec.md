# M12 Statistics

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

A statistics crate on top of the core (decisions.md, 13 December 2026, D16, D22): it holds statistics from its own sources and runs the checks that need them: join-key skew, cross joins of large tables, scan size, and evidence for relying on an unenforced key (D7). Statistics are not part of the core catalog.

## What a user can do when it is done

`chronicle --project models/ --stats <file>` warns about a join on a skewed key at the join condition (flag and input format open, grooming item 5).

## Done when

- a skewed-key join in a fixture produces one warning pointing at the join condition
- unknown statistics give no warning, never an error
- the crate uses only Chronicle's public API (D22) and Chronicle's certainty types (D10) for its facts
- aggregates only: row count, null fraction, distinct count, frequency of the most common values, never the values themselves; minimums, maximums and histogram bounds only on explicit request, marked sensitive (conventions R16)

## Notes

The missing-partition-filter check needs no statistics: partitioning and clustering are table properties from DDL (D11), and the rule is a habits rule (M13). Statistics come from fixtures here; connectors and `EXPLAIN` output can feed the same crate later. The input format is open (grooming item 5). Milestone order is grooming item 10.

Detailed design: `roadmap.md (statistics section)`.

## Tickets

- [M12-01 Statistics crate and skewed-join warning](issues/01-stats-crate-skewed-join.md)
- [M12-02 Cross join and scan estimate](issues/02-cross-join-and-scan-estimate.md)
