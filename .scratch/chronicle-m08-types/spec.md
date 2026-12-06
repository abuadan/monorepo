# M8 Types

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

Every expression has a type, so type mismatches are caught at compile time and `a + b` is known to be, for example, `int8 + int8 -> int8`.

## What a user can do when it is done

`chronicle --dialect postgres --project models/` reports `SUM(amount)` over a `text` column with labels at the use and the column definition.

## Done when

- the Postgres dialect types a corpus of expressions with known expected types
- a dialect adds a function with a signature in one call
- every call and operator points at its resolved signature; implicit casts are recorded

Detailed design: `roadmap.md (types section)`.

## Tickets

- [M8-01 Type mismatch, end to end](issues/01-type-mismatch-tracer.md)
- [M8-02 Operators and implicit casts](issues/02-operators-and-casts.md)
- [M8-03 Postgres function catalog as data](issues/03-postgres-function-catalog.md)
