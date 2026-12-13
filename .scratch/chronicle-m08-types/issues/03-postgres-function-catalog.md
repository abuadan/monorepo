# M8-03 Postgres function catalog as data

Type: task
Status: open
Blocked by: chronicle-m08-types/02

## Goal

Functions are declared per dialect as data (taken from dbt Fusion), so dialect authors add one in one call.

## Slice

Common Postgres functions, aggregates and window functions type-check; a non-aggregated column outside `GROUP BY` reports `NotAnAggregate`.

## Touches

- `FunctionCatalog` with `fn_sig!`-style declarations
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
