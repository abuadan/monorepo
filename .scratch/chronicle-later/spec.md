# Chronicle: later

Work decided or wanted but not scheduled in M20 to M31. Each item becomes a milestone folder, or tickets in one, when it is scheduled. The order of scheduled work is in [roadmap.md](../../rust/crates/chronicle/roadmap.md); decisions are cited as D-numbers from [decisions.md](../../rust/crates/chronicle/decisions.md).

## Dialects

- **More dialects:** BigQuery, DuckDB, a full Snowflake (`TRANSIENT`, `USE`, scripting), each with its function catalog, corpus baseline and view policies (D13). Each is a module of `chronicle-dialects` (usually a folder) or its own crate (D74). The second full dialect is chosen in M31.
- **`--custom`**: build a single-file dialect on demand, or run a binary built from a dialect crate, once several built-ins exist and the authoring workflow has been used (D74; design.md option A).
- **Verify Snowflake's unverified lexical readings:** run the worksheet queries in `chronicle-m20-base/research-q2-snowflake-corroboration.md` §4 against a live Snowflake account. Update Snowflake's declarations and its fixture's unverified list to match (D91). Needs an account; the free trial is enough.
- **SQLite gaps:** `INSERT OR REPLACE`, `ON CONFLICT`, `WITHOUT ROWID`, `@name`/`$name` parameters.

## SQL that needs more

- **Function bodies:** procedural bodies (`plpgsql` and similar) checked beyond one unchecked unit; `LANGUAGE sql` and `BEGIN ATOMIC` bodies as decided in D80.
- **Dynamic SQL** in three tiers (D81): Snowflake and BigQuery `EXECUTE IMMEDIATE` first; Postgres `EXECUTE` after procedural bodies.
- **`CHECK` against literal data:** a `CHECK` evaluated against the literal values an `INSERT ... VALUES` writes (constraints stored in M23).

## Tools around Chronicle

- **A dbt adapter:** map findings back to Jinja (`ref()`, `source()`) and read materialisation from dbt's own files, replacing the assertion comment (D58, D67).
- **More migration tools:** Liquibase and Alembic as tool kinds in `chronicle-migrations` (D54, D57).
- **More connectors:** drivers beyond Postgres behind feature flags in `chronicle-connect` (D31).
- **`chronicle-security`:** a crate on top once security needs its own data model; until then security is a rule family in `chronicle-lint` (D15, D35). Research items 7.1 to 7.6 in `.scratch/chronicle-opportunities/research.md`.

## Analysis on top

- **Printing the owned AST back as SQL** (`Display` for a target dialect): moved from M20-06 on 14 December 2026, until a front end (a fix, a rewrite) needs it.

- **Near-duplicate detection** in `chronicle-inspect`, from fingerprints built on top (D24, D35).
- **Reference engines as test oracles** (D86).
- **Arrow IPC output**, if a consumer needs it beside Parquet (D59).
- **A habits rule for session changes later files might rely on** in migrations, off by default (D55).
- **Statements that cannot run in a transaction**, beyond what operational rules cover (D64).
