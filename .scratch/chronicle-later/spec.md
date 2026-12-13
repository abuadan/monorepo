# Chronicle: later

Work on the roadmap with no tickets yet. Each becomes its own milestone folder when it is scheduled. Details: [roadmap.md](../../rust/crates/chronicle/roadmap.md).

- **More dialects:** `bigquery.rs`, `duckdb.rs`, a full `snowflake.rs` (`TRANSIENT`, `USE`, scripting), each with its function catalog.
- **`--custom FILE.rs`**, built on demand, after several built-in dialects exist and the authoring workflow has been used (design.md option A).
- **Templated projects read directly:** dbt models with Jinja (`ref()`, `source()`, YAML config), for example as a dbt dialect. Until then a dbt project is built first and `--project` points at its `target/run/` output (decisions.md, 6 December 2026).
- **Placeholders:** Flyway `${x}`, psql `:var`, `--placeholder name=value`.
- **Dynamic SQL:** constant `EXECUTE IMMEDIATE` strings checked as separate trees (Snowflake and BigQuery first).
- **`CHECK` against literal data:** a `CHECK` evaluated against the literal values an `INSERT ... VALUES` writes (stored in M7-13, typed in M8-02).
- **Function bodies:** `LANGUAGE sql` and `BEGIN ATOMIC` checked; procedural bodies later.
- **Lints:** SQL:2023 reserved words; statements that cannot run in a transaction.
- **Known gaps:** a dialect cannot remove a standard expression form; SQLite `INSERT OR REPLACE`, `ON CONFLICT`, `WITHOUT ROWID`, `@name`/`$name`; the standard lexical reference is not chosen.
- **Crates on top of the core** (decisions.md, 13 December 2026, D22; each uses only public API):
  - `chronicle-security`: toxic patterns, privilege-escalation chances, SQL injection paths (D15; research items 7.1 to 7.6 in `.scratch/chronicle-opportunities/research.md`), computed in memory, never written (conventions R16).
  - derived properties (for example `chronicle-properties`): nullability, keys, fan-out, ordering, row bounds from the relational IR, constraints with trust and function null behaviour (D20).
  - safety rules (data loss, unknown or stale facts treated as risky; D8, D10 item 33): grooming item 8.
  - comparing states (dev, `origin/master`, production) and duplicate detection with fingerprints (D24): pending Q6b.
- **Certainty friction** (D10 items 24 to 31): acceptances with reasons, baseline file, ratchet against the base branch, coverage number, source freshness and the stale-source rule, explain. Where acceptances and the baseline are stored is grooming item 4.
