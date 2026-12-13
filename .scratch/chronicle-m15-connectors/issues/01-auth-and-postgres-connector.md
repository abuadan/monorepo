# M15-01 chronicle-auth and the Postgres connector

Type: task
Status: open
Blocked by: chronicle-m07-names/06, chronicle-m07-names/12

## Goal

Real projects check against real databases.

## Slice

A Postgres connector reads schemas into the catalog as one more source compared side by side, with provenance and a time on every fact (decisions.md D10). No statistics (D16) and no grants, ownership or policies (D15).

## Touches

- `chronicle-auth`: the only crate that handles credentials, read from the environment
- connector trait and Postgres implementation

## Done when

Tests first (conventions.md).

- integration test against a local Postgres (opt-in)
- a disagreement between connector and project is `Conflicting`, as in M11
- no row values and no access information read (conventions R16)

## Out of scope

- BigQuery, Athena, Iceberg, Bigtable connectors

## Docs

- README.md
- decisions.md for approved dependencies
