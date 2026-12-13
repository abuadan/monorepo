# M7-05 Views and CREATE ... AS

Type: task
Status: open
Blocked by: chronicle-m07-names/04

## Goal

Models define views and `CREATE TABLE ... AS`; their columns come from binding their query, so downstream models can be checked against them.

## Slice

`revenue.sql` reads `v_orders.total` where `v_orders` is a view in another file; renaming the column in the view breaks `revenue.sql` with labels at both.

## Touches

- catalog: relation columns derived from a bound query
- binder: on-demand resolution of a view read by another view; cycle detection
- views as a standard building block with dialect policies (decisions.md D13): a re-resolution policy (what happens when a dependency changes; `*` expansion follows from it) and a drop policy (refuse, cascade, or the view becomes invalid with the cause recorded). This ticket implements the Postgres policies; other engines' policies come with their dialects, each with a corpus case

## Done when

Tests first (conventions.md).

- test: view columns derived, including aliases and `*` expansion
- test: views read in either file order
- test: a view cycle is one error naming the cycle

## Notes

- Until this ticket, `CREATE VIEW` lowers to `NotChecked` and is not in the catalog, so a query reading a view gets a false "no table named" error (roadmap.md, known gaps). `CREATE TABLE ... AS` already keeps and binds its query (M7-01 follow-up); this ticket adds the derived columns.

## Out of scope

- materialised view refresh semantics

## Docs

- roadmap.md
