# Chronicle: later

Work on the roadmap with no tickets yet. Each becomes its own milestone folder when it is scheduled. Details: [roadmap.md](../../rust/crates/chronicle/roadmap.md).

- **More dialects:** `bigquery.rs`, `duckdb.rs`, a full `snowflake.rs` (`TRANSIENT`, `USE`, scripting), each with its function catalog.
- **`--custom FILE.rs`**, built on demand, after several built-in dialects exist and the authoring workflow has been used (design.md option A).
- **Templated projects read directly:** dbt models with Jinja (`ref()`, `source()`, YAML config), for example as a dbt dialect. Until then a dbt project is built first and `--project` points at its `target/run/` output (decisions.md, 6 December 2026).
- **Placeholders:** Flyway `${x}`, psql `:var`, `--placeholder name=value`.
- **Dynamic SQL:** constant `EXECUTE IMMEDIATE` strings checked as separate trees (Snowflake and BigQuery first).
- **Function bodies:** `LANGUAGE sql` and `BEGIN ATOMIC` checked; procedural bodies later.
- **Lints:** SQL:2023 reserved words; statements that cannot run in a transaction.
- **Known gaps:** a dialect cannot remove a standard expression form; SQLite `INSERT OR REPLACE`, `ON CONFLICT`, `WITHOUT ROWID`, `@name`/`$name`; the standard lexical reference is not chosen.
