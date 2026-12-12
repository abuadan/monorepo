# Chronicle decisions

A dated record of settled decisions, newest first. Each says what was decided and why. To reopen one, add a new entry rather than editing an old one. Implementation history before 5 December 2026 is in git (`plan.md`, `completed.md`, `plan-implementation.md`, `plan-precedence.md`, removed in the documentation restructure).

## 12 December 2026: built-in dialects in `chronicle-dialects` (M6-01)

- **Built-in dialects live in `chronicle-dialects`, one file each, written against the `chronicle` facade only**: `standard.rs`, `snowflake.rs`, `sqlite.rs`. `chronicle-sqlite` is deleted; `sqlite.rs` is the example a user copies.
- **The CLI looks dialect names up in a `Registry`** (`Registry::builtin()`, `get`, `names`). `Dialect::from_str`, `Dialect::known_names` and `chronicle_dialect::UnknownDialect` are deleted; the registry has its own `UnknownDialect`, and the CLI reports it as `CliError::UnknownDialect` (exit 1, not clap's exit 2) with a `help:` line pointing at `sqlite.rs`.
- **The Snowflake POC becomes `snowflake`** (`snowflake.rs`, same rules; `--dialect snowflake-poc` is gone). `Dialect::snowflake_poc()` is deleted; parser tests build their own small dialect for `QUALIFY` and `@stage`, because the parser cannot depend on `chronicle-dialects`.
- **The facade's invariants run over every built-in dialect and lex with the dialect under test** (a dev-dependency cycle `chronicle` → `chronicle-dialects` is fine for an integration test). Lexing with the default config had made SQLite's `->` error span look misaligned.

## 12 December 2026: verification with Cargo and Bazel (M5-01)

- **Bazel is run and kept in step with Cargo.** This replaces the working rule "Cargo only, never run Bazel". Every crate's `BUILD.bazel` mirrors its Cargo targets, including integration tests (`tests/*.rs`) and doc tests (`rust_doc_test`). `bazel test //rust/crates/...` is part of verification. Why: the repository builds with Bazel (the pre-push hook runs `bazel build //rust/...` with clippy), and hand-written, untested `BUILD.bazel` files had drifted: the invariants and SQLite conformance tests and all doc tests ran under Cargo only.
- **One lint configuration for both builds.** Chronicle crates set `[lints] workspace = true`, and each `BUILD.bazel` turns the same table into a `lint_config` with `extract_cargo_lints` (rules_rust). Why: before, Cargo applied no workspace lints to Chronicle and Bazel's clippy used its defaults, so the two builds disagreed on what counted as clean.
- **Workspace cleanup.** Removed six unused workspace dependencies (`byteorder`, `digest`, `generic-array`, `hex`, `serde_test`, `sha2`) and the `-ld_classic` linker flag in `rust/.cargo/config.toml`, which the current linker ignores with a warning on every link.

## 6 December 2026: vertical slices, Postgres first, tickets in `.scratch/`

- **Milestones from M7 on are vertical slices.** Each one ships a check a user can run through `chronicle-cli`, built through every layer (owned AST, catalog, binder, types, CLI) for a narrow part of SQL, then widened. Why: under the layered order nothing a user could run improved until project analysis, and each layer would have been designed without a user of it.
- **Renumbered milestones.** Old → new: M7 owned AST, M8 catalog and binder and M12 project analysis → **M7 Names resolve**. M9 types → **M8**. M15 migrations → **M9**. M10 relational summary and M11 lineage → **M10**. Snapshots and drift (from old M8) → **M11**. Statistics (from old M10) → **M12**. Lint part of old M13 → **M13 Lint**. LSP part of old M13 → **M14 Editor**. M14 connectors → **M15**. Dated entries below keep the old numbers. roadmap.md's layer sections are now named by layer.
- **Lints come right before the editor and are switchable.** M13 Lint is its own milestone, directly before M14 Editor, and the editor shows lints through the same switches. Lints stay on by default (5 December decision unchanged). Each rule can be turned off with `--allow <rule>`, made an error with `--deny <rule>`, or all hidden with `--no-lint`, through one `LintConfig` that the language server reuses as settings. There is still no config file. Why: lints are opinions, not correctness, so users choose which they see.
- **Order fixes.** Migrations come before lineage, because broken edges need `SchemaChange` history. Lineage comes after `--project` exists. Statistics are proved with fixtures before connectors exist.
- **M7 needs only M6's registry and a minimal `postgres.rs`**, not the full hook rewrite, so the interpreter deletion runs alongside M7.
- **Postgres models and migrations are the first target**, matching the roadmap fixtures (orders/revenue, `pg_dump`, Flyway).
- **`rayon` is approved for parallel parsing.** Project analysis parses every file in parallel (pass 1) on rayon's thread pool, added in M7-02. Why: a work-stealing pool handles many files of uneven size without hand-written scheduling. This approves rayon only; other dependencies still need approval (conventions.md).
- **Outputs go in a queryable manifest.** The catalog, statistics, lineage and other results Chronicle produces are stored in one manifest that other tools can query, not in JSON or TOML files, which become hard to handle for very large projects. The format is not decided: Parquet is the leading candidate, with tables in a database as an alternative. Research ticket M10-04 compares them; any dependency it needs still needs approval. This replaces the earlier plan to decide an export format such as JSON: the 5 December drop of JSON and serde stands. Statistics fixtures (M12) use the same format.
- **dbt and other templated projects are checked through their built output.** The user builds the project (for example `dbt run`) and points `--project` at the output with the compiled SQL, so Chronicle needs no knowledge of Jinja. For dbt that is `target/run/`, which holds the statements dbt ran (`create view ... as (select ...)`), so models arrive as definitions; `target/compiled/` holds bare `SELECT`s whose names live only in the file name. Raw source tables are created nowhere in a dbt project, so without a snapshot (M11) or a connector (M15) references to them are unknown, not wrong (M7-06). Ephemeral models are inlined as CTEs and never appear as definitions. Reading templated sources directly, for example as a dbt dialect, is left for later. Why: it keeps templating out of the core, and compiled SQL is plain SQL that Chronicle already checks.
- **Tickets live in `.scratch/chronicle-mNN-<name>/`**, one folder per milestone: `spec.md` and `issues/NN-<slug>.md` with `Blocked by` lines (docs/agents/issue-tracker.md). Unscheduled work is in `.scratch/chronicle-later/spec.md`.

## 5 December 2026: direction after the design review

- **Aims:** SQL is checked at compile time; a CST and an owned AST serve linters and the LSP; a catalog holds table and column metadata and statistics (including join skew); lineage. Chronicle is both a library and a standalone application.
- **No logical planner or optimiser in Chronicle.** It is not needed for the aims. It is a future goal for others: a dialect or engine author must be able to build their own planner on Chronicle, so the semantic model is complete, typed and public, and no Chronicle crate defines plan or rule types. Constraints in [design.md](design.md#building-a-planner-on-chronicle). In its place, M10 is a read-only relational summary for lineage and statistics checks.
- **Add an owned AST lowered from the CST** (M7). The typed views over the CST stay for editors and lints. Why: meaning needs equality, hashing, visitors and operator identity, which a lossless CST cannot give.
- **Hybrid dialect model** (M6): data for what is tabular (lexing, words, operator levels, set operators, types, clause order); typed Rust hooks for grammar, lowering and functions; no string-named links. Why: easy for dialect authors, one mechanism, keeps the validated data that already works.
- **Built-in dialects live in `chronicle-dialects`, one file each** (`bigquery.rs`, `duckdb.rs`, ...), using only the public API, so a user's dialect file has the same shape. Users can use their own dialect without a Chronicle PR or release (custom binary first, then `--custom ./file.rs` built on demand).
- **Add expression typing** (M9) with function and operator signatures per dialect. Why: it was missing; compile-time correctness and `a + b` need it.
- **"Dialect" is the one name.** "Flavour" is not used; the tabular data part of a dialect is `DialectTables`.
- **The command line is the project configuration**, plus the library API; no config file. `chronicle --dialect NAME --project PATH|"SQL"` (and `--migrations PATH`, below) for built-ins, `chronicle --custom FILE.rs --project ...` for your own. `--project` takes a folder, a repository, a file or quoted SQL. An unknown dialect name is an error listing the built-ins and pointing at the example dialect.
- **Crates and ownership.**
  - `chronicle-cli` holds the `chronicle` binary and is the one entry point (parsing, checking, catalog, lineage, migrations, linting). The `chronicle` crate becomes a library facade only. Why: the CLI depends on everything, so it must be a crate nothing else depends on.
  - `chronicle-catalog` holds tables, columns, types and statistics, defines `SchemaChange` (create, replace, alter, drop or rename, with file, span and sequence position) and turns owned-AST DDL into `SchemaChange` values. Its sources (snapshot, replayed migrations, project definitions, connectors) are compared side by side. It reports drift and does no I/O.
  - `chronicle-lineage` builds column lineage from the relational summary and uses `SchemaChange` history to mark broken edges.
  - `chronicle-migrate` is a separate crate and binary that handles migrations only (below). It keeps no schema afterwards. Its binary does only what the crate does; `chronicle` is the entry point that combines everything, so the two binaries do not compete. The `chronicle-migrate` binary accepts built-in dialects only (it depends on `chronicle-dialects`, M6) and has no `--custom`. A custom dialect runs migrations through `chronicle --custom ... --migrations ...` or through the user's own binary built with `chronicle_cli::run`, which includes migrations. Why: one place handles custom dialects.
  - `chronicle-lint` holds lint rules.
  - Dependencies run `chronicle-migrate` → `chronicle-catalog` → `chronicle-ast`, lineage → catalog, CLI → everything.
- **Models are unordered; migrations are ordered and separate.** This replaces an earlier entry in this list ("files are not ordered, except each object's history"). A review showed that rule flags valid migrations: `2024/002.sql` reads `orders.amount` before `2025/007.sql` drops it.
  - `--project` (models and queries) is checked in three passes against the catalog's current state: syntax, catalog, references. File order does not matter. Within a file, statements run top to bottom.
  - `--migrations` is handled by `chronicle-migrate`.
    - Files are ordered by version: `V2` before `V10`, `2024/` before `2025/`, then top to bottom within a file.
    - Each statement is checked against the state at its step, using a temporary running state built from catalog types.
    - A drop that breaks an earlier migration's view is flagged at the drop.
    - Flyway `V`/`R`/`U`, `.up.sql`/`.down.sql` and dbmate sections are recognised. Down and undo files are outside the forward sequence.
    - The output is an ordered list of `SchemaChange` values that the catalog and lineage consume. So a model selecting a dropped column gets an error naming the create and the drop, and lineage shows the edge as broken.
  - Combined run: `chronicle --dialect postgres --migrations ./migrations --project ./models`.
- **Schema changes belong in migrations.** Migrations are identified by where the user puts them (`--migrations PATH`), never guessed from file contents. A file of plain `CREATE`s is valid in either set.
  - A `--project` file that alters, drops or renames an object it does not define is reported as "schema change in a project file: move it into the migrations set", and those changes are not applied to the catalog. This includes objects known only from a snapshot or connector. Why: otherwise schema and table state cannot be traced.
  - Exemption: changes to an object the same file defines, anywhere in the file, keep it a project file and are applied top to bottom. This covers temporary tables and the rerun-safe pattern `DROP TABLE IF EXISTS x; CREATE TABLE x ...`, where the drop comes before the create.
  - In `--project`, `CREATE OR REPLACE` is a definition, not a change, so it never triggers this rule. Two project files creating the same object, with or without `OR REPLACE`, is an error.
  - In `--migrations`, `CREATE OR REPLACE` of an existing object is a change: a `SchemaChange::Replace` that updates the running state. A plain `CREATE` of an existing object is an error. Repeatable migrations (Flyway `R__`) run after all versioned ones, in name order, and each is checked against the state the versioned migrations leave.
- **Per-file context is read top to bottom in every pass.** `SET search_path`, `USE db` and temporary tables are tracked statement by statement inside each file, both when definitions are collected (so `SET search_path = analytics; CREATE VIEW v ...` registers `analytics.v`) and when references are checked. This needs no order between files. Unqualified names before any `SET`/`USE` take the dialect's default schema.
- **Temporary tables are scoped to their file** and shadow a permanent table of the same name. Snowflake `TRANSIENT` is not temporary.
- **Schema snapshots are compared, not stacked.** A snapshot is `pg_dump` output or `structure.sql`, and describes the database as it is now.
  - Sources are combined side by side: the snapshot, the schema `chronicle-migrate` produces by replaying migrations (from empty), and the project's definitions. Migrations are never applied on top of a snapshot, so nothing is applied twice.
  - An object in only one source is taken from it. When sources disagree about an object, that is drift. It is reported as its own finding naming the sources.
  - Disagreeing columns become unknown, so queries using them are reported as partial ("can't verify"), not as errors. Why: there is no way to know which source is current, so a disagreement means something went wrong.
  - Reading a dump is dialect-specific, a snapshot reader in the dialect:
    - client meta-commands (`\connect`, `\restrict`) and `COPY ... FROM stdin` data are skipped;
    - `SET` and `set_config('search_path', ...)` are honoured;
    - `ALTER TABLE ... ADD CONSTRAINT`, `CREATE SEQUENCE ... OWNED BY` and defaults update the schema;
    - ownership, `GRANT`, `COMMENT ON` and extensions are read without changing the schema and without findings.
  - **Not decided: a snapshot as a migration baseline.** This is an open question that needs further investigation and clarification. Until then, migrations replay from empty and a snapshot is only compared. The question, usage examples and what to investigate are in [roadmap.md, open questions](roadmap.md#q1-can-a-schema-snapshot-be-a-migration-baseline).
- **Rerun-safety lints are core warnings for every script**, in `chronicle-lint`, not only for migrations.
  - They cover `DROP` without `IF EXISTS`, `CREATE` without `IF NOT EXISTS` (or `OR REPLACE`), and `ADD`/`DROP COLUMN` without the guard.
  - They fire only where the dialect supports the guard, and each comes with a fix.
  - Why: even one-off scripts should be safe to rerun after a partial failure. This is rerun safety, not rollback.
- **Placeholders are opaque tokens.** Examples are Flyway `${x}` and psql `:var`.
  - The style is chosen by a CLI option and passed to the lexer settings for that run. It belongs to the tool, not the dialect, and psql's `:var` collides with `:name` parameters.
  - A placeholder where SQL syntax is expected is reported as "can't check here".
  - `--placeholder name=value` supplies values.
  - Jinja control flow is out of scope.
- **Function bodies.**
  - `LANGUAGE sql` and `BEGIN ATOMIC` bodies are checked as SQL.
  - Procedural bodies (`plpgsql` and similar) are consumed as one unchecked unit for now; checking them comes later.
  - Non-SQL languages are opaque.
  - Top-level scripting (BigQuery, Snowflake, T-SQL) belongs to those dialects' grammars.
- **Dynamic SQL is checked in three tiers.**
  - A constant `EXECUTE` string is fully checked: unescaped with the dialect's rules, parsed as a separate tree with positions mapped back to the file, and checked against the catalog, with `?`/`$n` matched to `USING` arguments. DDL inside it is a schema change.
  - Constant parts joined with run-time parts are checked, with the run-time parts treated as placeholders.
  - A bare variable is reported as unchecked.
  - Snowflake and BigQuery top-level `EXECUTE IMMEDIATE` comes first. Postgres `EXECUTE` lives in PL/pgSQL bodies, so it waits for procedural-body checking.
  - Conventions R10 gains an exception: SQL inside `EXECUTE` is code, but literals inside it stay hidden.
- **Hooks replace the `Rule` interpreter entirely.** Accepted loss: hooks expose only their first words to tools, not the full grammar.
- **`--custom FILE.rs` waits** until several built-in dialects exist and the authoring workflow has been used; the custom-binary route (`chronicle_cli::run`) comes first.
- **A dialect is one `.rs` file by convention, and a crate is allowed.** A crate builds its own binary through `chronicle_cli::run`; `--custom` accepts either a `.rs` file (built on demand) or a path to such a binary (run with the same arguments). Chronicle never builds a user's crate.
- **TOML and JSON are dropped, not parked.** No dialect files, no `chronicle.toml`, no rule notation, no `--format json`, no serialised tree. Consequences: no `serde`/`toml` dependency requests; syntax kind numbers need not be stable across versions; third parties use Chronicle through the Rust crates.
- **Take from sqlparser-rs:** owned AST, visitors, printing SQL back, dialect hooks in Rust. **From DataFusion:** the catalog interface, and its shape as the model for a third-party planner. **From dbt Fusion:** per-dialect function and type catalogs, compile-time column lineage, whole-project static analysis, one binary with an LSP. See [design.md](design.md#what-we-take-from-sqlparser-rs-and-dbt-fusion).
- Documentation restructured into README, roadmap, design, decisions and conventions.

## 4 December 2026: dialects, grammar, diagnostics (M2 to M4)

- **Dialects are built with `Dialect::builder` and validated once in `build()`.** `Dialect` can only come from the builder; built-ins (`standard`, `snowflake_poc`) use the public builder. It is `Arc`-backed, cheap to clone, `Send + Sync`.
- **The parser holds only structural words** (`SELECT`, `WITH`, `RECURSIVE`, `AS`, `DISTINCT`/`ALL`, `[NOT] MATERIALIZED`); clauses, forms, joins, statements, operators, set operators and data types are dialect data.
- **Roles versus private kinds.** If the core knows what a construct means it owns the node kind and the dialect supplies words (`QUALIFY` is the `WindowFilter` role); novel syntax gets a dialect-allocated private kind, opaque to analysis.
- **Operator precedence is relative.** A dialect places levels with `TighterThan`/`LooserThan`; the table compiles them to binding powers. `NOT` is looser than comparison; `IS` looser than comparison; `IN`/`LIKE`/`BETWEEN` between comparison and arithmetic; comparison and predicate levels are non-associative.
- **Operators, names and words are types**: `Form` of `Word`/`Symbol` parts, `Name`/`NodeName` checked at compile time by macros, `ClauseKey`, `LevelKey`; errors carry these instead of strings.
- **Identifier quoting and subscripts are declared per dialect** and independent (standard: `"` only, subscripts on; T-SQL style: `[..]`, subscripts off).
- **`SyntaxKind` is an open `u16` newtype**, not an enum: dialect kinds start at `SyntaxKind::CORE_END` and `kind_from_raw` cannot panic. Kept CamelCase constants to avoid renaming about 100 call sites.
- **`Parse` stores the green tree and its dialect**, so it is `Send + Sync` and names private kinds.
- **Name policy:** a small structural reserved list by default; dialects tighten it with `reserve`; the full SQL:2023 reserved list becomes a lint.
- **`miette` removed**; `chronicle-diagnostics` is the one diagnostic model and renderer.
- **Spec enums are exhaustive** (no `#[non_exhaustive]` inside the workspace), so adding a variant is a compile error at every match.
- `MAX_DEPTH`, lookahead of two tokens and the 300-line module guideline were chosen, not derived. A left-associative chain of 128,000 operators parses in about 2.4 s including printing; the O(n) wrap insert is not a problem below about 100,000 operators.
- Reference engines are optional differential test oracles, never a runtime dependency.

## 4 December 2026: safety and foundations (M0, M1)

- **Trivia is placed by the sink under one rule**, not by each production (`bump_trivia` deleted).
- **A token with a lexical error stays in the tree** inside an `Error` node, and its error is reported once.
- **`SourceText` proves the source fits Rowan's `u32` offsets**; an oversized source gives an empty `Root` and one error instead of a panic.
- **Leading- and trailing-dot numbers are supported** (`.5`, `5.`, `.5E3`), following SQL:1999/2016 `<exact numeric literal>`; a `.` after a name, quote, `)`, `]` or digit is a qualifier.
- **Names are always identifier tokens**, even when spelled like a reserved word; `Keyword` tokens only where parsed as keywords.

## November 2026: foundations

- **CST-first with Rowan** and a handwritten recursive-descent grammar emitting events (rust-analyzer style). The CST is the lossless source of truth; it is not a persistence format.
- **The caller chooses the dialect.** The scanner has no dialect policy; lexical options are data about token shapes.
- **Spans are half-open UTF-8 byte ranges**; token text is borrowed from the source.
- **Keyword baseline:** `data/keywords.txt` holds the 376 SQL:2023 reserved words (ISO/IEC 9075-2:2023 clause 5.2, transcribed from Modern SQL; Corrigendum 1:2026 checked, no change); `data/non_reserved.txt` holds 330 non-reserved words. A build script generates the `Keyword` enum, the pattern LakeSail's parser uses. See `chronicle-dialect/KEYWORDS.md`.
- **The corpus is a baseline, not a parity target**: entries have only `id` and `sql`, one file per dialect.
- **The sqlparser-rs corpus is a ratchet** (December 2026): its cases live in `chronicle-benchmark/corpus/upstream/` in the same `id` + `sql` form, with IDs `<dialect>_<line>`. A generated `accepted.txt`, kept apart from the cases, lists what Chronicle accepts, and a test fails if that set changes in either direction. A regression fails outright; a gain fails until the list is refreshed. This guards progress without making upstream parity the goal.
- Rust-specific lexer behaviour (rustc's literal suffixes) is not adopted for SQL; only the lesson of keeping lexical facts and letting the parser diagnose.
- Short SQL-local names (`Sql`, `SyntaxKind`), no redundant `Sql` prefixes.

## References

- SQL:2023: https://www.iso.org/standard/76584.html ; Corrigendum 1:2026: https://webstore.iec.ch/en/publication/115544
- Modern SQL reserved words: https://modern-sql.com/standard/2023/reserved-words
- LakeSail keyword generator: https://github.com/lakehq/sail/blob/main/crates/sail-sql-parser/build.rs
- sqlparser-rs: https://docs.rs/sqlparser/latest/sqlparser/
- DataFusion, extending SQL: https://datafusion.apache.org/library-user-guide/extending-sql.html
- dbt Fusion: https://github.com/dbt-labs/dbt-fusion and https://docs.getdbt.com/blog/dbt-fusion-engine
