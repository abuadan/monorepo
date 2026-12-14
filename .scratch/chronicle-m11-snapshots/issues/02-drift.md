# M11-02 Drift between sources

Type: task
Status: open
Blocked by: chronicle-m11-snapshots/01, chronicle-m09-migrate/01, chronicle-m07-names/06, chronicle-m08-types/05

## Goal

No source is assumed to be the truth; disagreements mean something went wrong and must be visible.

## Slice

A column whose type differs between the snapshot and the replayed migrations is `Conflicting`, naming both sources, and gets one drift finding; queries using it are `Unknown(DependsOn)` (decisions.md D10).

## Touches

- catalog sources compared side by side
- drift finding
- column types compared as resolved types, not as written (`int4` and `integer` agree in Postgres), so this needs M8-05 and through it M8-04; project definitions are already reached through M9-01 → M7-05 → M7-02
- the `Conflicting` state from M7-06; optional source precedence per environment settles a conflict while keeping the losing value visible (D10 item 5)

## Done when

Tests first (conventions.md).

- test: object in one source only is taken from it
- test: drift finding names the sources and spans
- test: a query on a conflicting column is `Unknown(DependsOn)`, not an error

## Out of scope

- snapshot as baseline (03)

## Docs

- roadmap.md
