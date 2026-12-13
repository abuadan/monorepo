# M8-01 Type mismatch, end to end

Type: task
Status: open
Blocked by: chronicle-m07-names/03, chronicle-m07-names/12

## Goal

Thread typing through the existing slice with one aggregate before building the full registry.

## Slice

`SELECT SUM(amount) FROM orders` where `amount` is `text` reports `NoMatchingSignature` naming the use and `amount`'s definition.

## Touches

- one aggregate (`sum`) as a catalog entry with *built in* provenance, supplied by the dialect (decisions.md D11)
- column types from the catalog
- type checker over the bound model; `Unknown` propagates with its reason (M7-06, D10)

## Notes

- The signature form must express type variables, since `sum` is polymorphic over numeric types and M8-03 reuses the form for `COALESCE(T, T) -> T` and `ARRAY_AGG(T)`; see design.md dialect model for the `fn_sig!` style. The implicit-cast table is M8-02.

## Done when

Tests first (conventions.md).

- test: error kind and both spans
- test: `SUM(amount)` over `numeric` is clean and typed `numeric`
- test: an `Unknown` column type gives no error

## Out of scope

- operators (02)
- full catalog (03)

## Docs

- roadmap.md
