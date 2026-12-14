# M31 Across engines

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m31-across-engines)). Design: [design.md, references across engines](../../rust/crates/chronicle/design.md#references-across-engines-d61). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

A project spanning engines checks names that cross from one engine to another, declared in the environment and interpreted by dialect hooks, and a second full dialect exists (D12, D61).

## What a user can do when it is done

A Trino model reading `postgres.public.orders` resolves to the `warehouse` engine's object with types seen through Trino's connector mapping; a BigQuery `EXTERNAL_QUERY` string is parsed and bound as Postgres SQL, with errors pointing inside the string.

## Done when

- federated catalogs: an engine's catalog map names other engines; types cross through per-connector type mappings declared as casts (D5, D61)
- SQL inside strings: a function hook declares an argument as SQL for an engine; constant strings are embedded sources with mapped spans; non-literal strings are `Unknown(NotChecked)`
- shared metastores: two engines declared as sharing one catalog see the same objects
- undeclared cross-engine names are `Unknown(NoSource)` with a fix
- a second full dialect passes its corpus as Postgres did in M20 (roadmap.md Q4)

## Tickets (titles; written in full when the milestone starts)

1. Research: choose the second dialect (roadmap.md Q4)
2. The second full dialect: hooks, lowering, corpus baseline
3. Federated catalogs and per-connector type mappings
4. SQL inside strings as embedded sources
5. Shared metastores
