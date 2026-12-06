# M12 Statistics

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

The catalog holds statistics and queries get warnings that need them: join-key skew, missing partition filters, scan size.

## What a user can do when it is done

`chronicle --project models/ --stats <manifest>` warns about a join on a skewed key at the join condition.

## Done when

- a skewed-key join in a fixture produces one warning pointing at the join condition
- unknown statistics give no warning, never an error

## Notes on inputs

- Statistics fixtures use the manifest format researched in M10-04 (decisions.md, 6 December 2026).

## Notes

Statistics come from fixtures here; connectors (M15) later fill the same model.

Detailed design: `roadmap.md (relational summary and statistics section)`.

## Tickets

- [M12-01 Statistics in the catalog and skewed-join warning](issues/01-catalog-statistics.md)
- [M12-02 Partition filter, cross join and scan estimate](issues/02-partition-and-cross-join-warnings.md)
