# M15-01 chronicle-auth and the Postgres connector

Type: task
Status: open
Blocked by: chronicle-m12-stats/01

## Goal

Real projects check against real databases.

## Slice

A Postgres connector reads schemas and statistics (`pg_stats`) into the catalog as one more source compared side by side.

## Touches

- `chronicle-auth`: the only crate that handles credentials, read from the environment
- connector trait and Postgres implementation

## Done when

Tests first (conventions.md).

- integration test against a local Postgres (opt-in)
- drift between connector and project is reported as in M11
- no row values read

## Out of scope

- BigQuery, Athena, Iceberg, Bigtable connectors

## Docs

- README.md
- decisions.md for approved dependencies
