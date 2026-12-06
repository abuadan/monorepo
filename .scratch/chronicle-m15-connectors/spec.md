# M15 Connectors

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

Catalogs are filled from real databases (schemas and statistics, never row values), with credentials handled in one crate.

## What a user can do when it is done

`chronicle --dialect postgres --connect $DATABASE_URL --project models/` checks models against the live schema.

## Done when

- the Postgres connector fills the same catalog model the fixtures use
- every new dependency and any credential use was approved

Detailed design: `roadmap.md (connectors section)`.

## Tickets

- [M15-01 chronicle-auth and the Postgres connector](issues/01-auth-and-postgres-connector.md)
