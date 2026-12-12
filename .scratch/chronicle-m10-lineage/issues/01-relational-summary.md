# M10-01 Relational summary per query

Type: task
Status: open
Blocked by: chronicle-m07-names/04, chronicle-m07-names/08

## Goal

Lineage and statistics checks are written once against a few relational facts, not every syntax form of every dialect.

## Slice

Library users get, for each query, subquery and CTE: sources, joins with type and keys, filters and the source each applies to, output columns with the inputs and expressions they depend on, grouping and aggregates.

## Touches

- summary types (public, read-only, no planner types)
- built from the semantic model

## Done when

Tests first (conventions.md).

- test: the same summary for a query written as a CTE, a subquery and a `USING` join
- test: filter attribution to the right source

## Notes

- Each part of the summary records which step produced it (CTE name, subquery alias or position) and equality ignores that record, like spans; lineage reads the steps from it, because CTE steps are persisted and compared between commits ([design.md, identity in the semantic model](../../../rust/crates/chronicle/design.md#identity-in-the-semantic-model)).

## Needs scoping

- Whether the summary includes types. The facts above (sources, joins, filters, output columns, grouping) need only resolved names (M7). The question is whether each output column should also carry its data type, for example `revenue: numeric`. If yes, this ticket waits for type checking (M8). If no, anything that needs types, such as the planner door check (06), reads them from the semantic model instead. To scope: which checks over the summary (M12 statistics, lineage) need types.

## Out of scope

- statistics checks (M12)

## Docs

- design.md building a planner
