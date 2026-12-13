# M8-03 Postgres built-in functions as catalog entries

Type: task
Status: open
Blocked by: chronicle-m08-types/02, chronicle-m07-names/12, chronicle-m07-names/13, chronicle-m07-names/14

## Goal

Functions are declared per dialect as data (taken from dbt Fusion), so dialect authors add one in one call. Each declaration becomes a catalog entry with *built in* provenance (decisions.md D11); there is no separate function registry.

## Slice

Common Postgres functions, aggregates and window functions type-check; a non-aggregated column outside `GROUP BY` reports `NotAnAggregate`.

## Touches

- `fn_sig!`-style declarations on the dialect builder, loaded as function entries in the catalog (M7-12), looked up the same way as `CREATE FUNCTION` entries
- aggregate and window rules; `NotAnAggregate` uses meaning equality (M7-14) and the dialect's `GROUP BY` policies: grouping by output name or position, `GROUP BY ALL`, functional dependency on an *enforced* primary key only, `ANY_VALUE`, and settings such as `ONLY_FULL_GROUP_BY` (`Unknown(SessionSetting)` when unknown) (decisions.md D24 item 9)
- function properties: volatility and null behaviour; table functions declare output columns and row behaviour (D11, D23 item 3)

## Done when

Tests first (conventions.md).

- a corpus of expressions with expected types passes
- test: `.function(fn_sig!(...))` on a test dialect adds a callable function
- test: `NotAnAggregate` kind and span

## Out of scope

- other dialects' catalogs (chronicle-later)

## Docs

- roadmap.md
- design.md dialect model
