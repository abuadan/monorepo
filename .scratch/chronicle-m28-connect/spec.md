# M28 `chronicle-connect` and ingestion

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md#m28-chronicle-connect-and-ingestion)). Design: [design.md, sources and ingestion](../../rust/crates/chronicle/design.md#sources-and-ingestion). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md). Decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Goal

Facts about databases reach Chronicle as committed declaration SQL and cached property values, fetched through a transport-only side crate or offline, and Chronicle never changes a database (D31 to D33, D56, D65, D87).

## What a user can do when it is done

```sh
chronicle refresh --env prod          # regenerate sources/prod/warehouse/*.sql and the property cache
chronicle refresh --env prod --offline   # write the retrieval queries for someone with access to run
```

The diff of a refresh shows drift; CI checks offline from the committed declarations.

## Done when

- `chronicle-connect` opens a Postgres connection by the user's chosen method, runs given queries and returns rows; it refuses any statement whose effect is a write, a schema change or a session change beyond what reading needs (D31, D65)
- the catalog generates retrieval queries in the engine's dialect from property definitions; only defined properties are fetched
- generated declarations carry a header (source, environment, engine, time, completeness) and go to a fixed folder per environment and engine (D32)
- property values live in a local Parquet cache, never committed unless the definition allows, and never when sensitive (D33, D60)
- applied migrations are read from the tool's history table and committed with the declarations (D56)
- the offline route writes queries and reads their JSON or Parquet results (D60)
- a committed `pg_dump --schema-only` declared in `chronicle.toml` is read as an observed source; a dump and a refresh that disagree are `Conflicting` (D87)

## Notes

- `chronicle-auth` (old M15-01) is gone: a connection names how to obtain credentials, never the secret (D46).
- Engine drivers sit behind feature flags; any new dependency needs approval.
- Carried from the deleted M15-01 and M11-01 (dump reader).

## Tickets (titles; written in full when the milestone starts)

1. `chronicle-connect` with Postgres: connection methods, read-only refusal (old M15-01; D31, D65)
2. Retrieval queries generated from property definitions (D31)
3. `chronicle refresh`: generated declarations with headers (D32)
4. Property cache (D33)
5. Applied migrations from history tables (D56)
6. The offline route (D31, D60)
7. Schema dump reader for Postgres (old M11-01; D87)
8. Statistics retrieval for the shipped definitions (D16)
