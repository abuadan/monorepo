# M9 Migrations

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

Migrations are checked in version order, each statement against the schema at its step, and their history feeds the catalog so models and lineage can explain a dropped column.

## What a user can do when it is done

`chronicle --dialect postgres --migrations migrations/ --project models/` reports "`orders.amount` does not exist: created in `2024/001.sql`, dropped in `2025/007.sql`".

## Done when

- the 001/002/007 fixture gives no error on 002, flags the drop in 007 as breaking 002's view
- a model selecting `orders.amount` gets one error naming the create and the drop

## Notes

Migrations replay from an empty schema. Using a snapshot as a baseline is open (M11-03).

Detailed design: `roadmap.md (migrations section)`.

## Tickets

- [M9-01 Ordered replay, end to end](issues/01-ordered-replay-tracer.md)
- [M9-02 Flyway, golang-migrate and dbmate file kinds](issues/02-migration-file-kinds.md)
- [M9-03 Migrations combined with models](issues/03-migrations-with-models.md)
- [M9-04 chronicle-migrate binary](issues/04-chronicle-migrate-binary.md)
