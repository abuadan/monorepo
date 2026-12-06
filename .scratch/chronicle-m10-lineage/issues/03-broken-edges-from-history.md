# M10-03 Broken edges from SchemaChange history

Type: task
Status: open
Blocked by: chronicle-m10-lineage/02, chronicle-m09-migrate/03

## Goal

Lineage should explain a break, not only show one.

## Slice

An edge to `orders.amount` is shown as broken: "dropped in `2025/007.sql`"; without history it says "unknown column" only.

## Touches

- `chronicle-lineage` reads `SchemaChange` history

## Done when

Tests first (conventions.md).

- test: drop and rename both mark the edge broken with the right statement
- test: no history gives the plain unknown-column break

## Docs

- roadmap.md
