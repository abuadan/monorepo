# M11-02 Drift between sources

Type: task
Status: open
Blocked by: chronicle-m11-snapshots/01, chronicle-m09-migrate/01

## Goal

No source is assumed to be the truth; disagreements mean something went wrong and must be visible.

## Slice

A column whose type differs between the snapshot and the replayed migrations gets one drift finding naming both sources; queries using it are `Partial`.

## Touches

- catalog sources compared side by side
- drift finding
- drifted columns become `Unknown`

## Done when

Tests first (conventions.md).

- test: object in one source only is taken from it
- test: drift finding names the sources and spans
- test: a query on a drifted column is `Partial`, not an error

## Out of scope

- snapshot as baseline (03)

## Docs

- roadmap.md
