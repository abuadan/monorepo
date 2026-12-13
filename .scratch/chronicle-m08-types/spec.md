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

Types are an open mechanism (decisions.md, 13 December 2026, D4 to D6): capability traits, built-ins as building blocks, casts that declare applicability, failure and loss, literal validation as a capability, and SQL-defined types as generic kinds. Functions and operators are catalog entries with *built in* provenance (D11).

Detailed design: `roadmap.md (types section)`.

## Tickets

- [M8-01 Type mismatch, end to end](issues/01-type-mismatch-tracer.md)
- [M8-02 Operators and implicit casts](issues/02-operators-and-casts.md)
- [M8-03 Postgres built-in functions as catalog entries](issues/03-postgres-function-catalog.md)
- [M8-04 Open type mechanism](issues/04-open-type-mechanism.md)
- [M8-05 SQL-defined types](issues/05-sql-defined-types.md)
