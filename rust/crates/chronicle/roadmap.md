# Chronicle roadmap

Updated 12 December 2026. The aim is in [README.md](README.md); the reasoning behind each layer is in [design.md](design.md). Every milestone follows [conventions.md](conventions.md): tests first, delete what is replaced, verified with Cargo and Bazel.

## Overview

**Milestones are vertical slices** (decided 6 December 2026). From M7 on, each milestone ships a check a user can run through `chronicle-cli`, built through every layer for a narrow part of SQL and then widened. Postgres models and migrations are the first target. Work is tracked as tickets in `.scratch/` (one folder per milestone, `issues/NN-*.md`, with `Blocked by` lines). The sections after "Done" describe each **layer's** design. They are named by layer, not by milestone, and the table says which milestone builds each one.

| Milestone | Outcome | Layers it builds | Tickets | State |
|---|---|---|---|---|
| M0 Safety | no known panics; lossless over generated input | | | done |
| M1 Foundations | parser layout, trivia in the sink, typed errors, `Send` parse results, `LineIndex` | | | done |
| M2 Grammar | expressions (Pratt), names, joins, statements, recovery, DML, DDL, windows | | | done |
| M3 Dialects | dialects defined outside the parser; lexical options; extensions; conformance harness; SQLite example | | | done |
| M4 Diagnostics | one diagnostic model, Rust-style renderer, suggestions, `chronicle --check` | | | done |
| M5 Simplify | verification in the real workspace; one parse entry point; binary in `chronicle-cli` | [Simplify](#m5-simplify) | `.scratch/chronicle-m05-simplify` | done |
| **M6 Dialects** | `chronicle-dialects` registry, minimal Postgres, typed hooks replace the interpreter, `chronicle_cli::run` | [Dialect model v2](#m6-dialect-model-v2) | `.scratch/chronicle-m06-dialects` | in progress (M6-01, M6-02 done) |
| **M7 Names resolve** | `chronicle --project` reports unknown tables and columns across files in any order | [Owned AST](#owned-ast), [Catalog and binder](#catalog-and-binder), [Project analysis](#project-analysis) | `.scratch/chronicle-m07-names` | in progress (M7-01 done) |
| **M8 Types** | type mismatches reported; every expression typed | [Types](#types) | `.scratch/chronicle-m08-types` | planned |
| **M9 Migrations** | `--migrations` replayed in order; dropped columns explained in models | [Migrations](#migrations) | `.scratch/chronicle-m09-migrate` | planned |
| **M10 Lineage** | relational summary; project column lineage; broken edges; manifest of outputs (format researched in M10-04) | [Relational summary](#relational-summary-and-statistics), [Lineage](#lineage) | `.scratch/chronicle-m10-lineage` | planned |
| **M11 Snapshots and drift** | `pg_dump` read; drift reported; Q1 decided | [Catalog and binder](#catalog-and-binder) (snapshots), [Q1](#q1-can-a-schema-snapshot-be-a-migration-baseline) | `.scratch/chronicle-m11-snapshots` | planned |
| **M12 Statistics** | statistics in the catalog (from fixtures); skew, partition and cross-join warnings | [Relational summary and statistics](#relational-summary-and-statistics) | `.scratch/chronicle-m12-stats` | planned |
| **M13 Lint** | `chronicle-lint`; rerun-safety guards with fixes; rules switchable per rule (`--allow`, `--deny`, `--no-lint`) | [Editor and lint](#editor-and-lint) (lint part) | `.scratch/chronicle-m13-lint` | planned |
| **M14 Editor** | research on how to build the language server; then diagnostics, hover, go-to-definition, completion, lineage | [Editor and lint](#editor-and-lint) (LSP part) | `.scratch/chronicle-m14-lsp` | planned |
| **M15 Connectors** | catalogs filled from real databases | [Connectors](#connectors) | `.scratch/chronicle-m15-connectors` | planned |

Work not yet scheduled (more dialects, `--custom FILE.rs`, placeholders, dynamic SQL, function bodies) is listed in `.scratch/chronicle-later/spec.md`.

M5 must finish before M7, and so must M6's registry and minimal Postgres. M6's hook rewrite then runs alongside M7. M13 Lint sits right before M14 Editor, which shows lints through the same switches; it needs only M7's DDL lowering, so it can start earlier if wanted. Migrations (M9) come before lineage (M10), because broken edges need `SchemaChange` history. Statistics (M12) are proved with fixtures before connectors (M15) fill the same model.

**Not on the roadmap: a logical planner or optimiser.** Chronicle does not implement one. Every milestone from M7 on must keep the constraints in [design.md, building a planner on Chronicle](design.md#building-a-planner-on-chronicle), so a third party can write one on top.

## Done (M0 to M4)

The parser half: a lossless Rowan CST with exact UTF-8 byte spans; a two-stage lexer configured by `LexicalConfig` (quote forms, escapes, string prefixes, parameters, nested comments, extra operators, subscripts); a recursive-descent grammar with a Pratt expression parser reading a dialect operator table; queries, set operations with precedence, CTEs, joins, windows, `INSERT`/`UPDATE`/`DELETE`/`MERGE`, `CREATE`/`ALTER`/`DROP`; multi-statement files with recovery at statement, clause and list boundaries; dialects built with `Dialect::builder` and validated once; the typed CST views in `chronicle-views`; logical `DataType`; one diagnostic model with suggestions; `chronicle --check`. Details and dates: [decisions.md](decisions.md).

**Verification state:** met (12 December 2026, M5-01). In the real workspace, `cargo test` runs 268 tests in 28 test binaries and passes; `cargo clippy --all-targets -- -D warnings` is clean with the workspace lints; `bazel test //rust/crates/...` passes 18 targets covering the same tests, with clippy and the same lints. See [conventions.md, current state](conventions.md#current-state).

## M5 Simplify

Act on the design review ([design.md, questions](design.md#design-questions)). Each step deletes code; no behaviour change except the public parse API.

1. **One parse entry point.** *Done 12 December 2026 (M5-02).* `parse(source, &dialect) -> Parse`; callers use `.into_result()`. `parse_events*` and `parse_with_recovery` are gone from the public API; `Event` and `Input` are crate-private.
2. **Remove the `TreeSink` trait** (one implementation). *Done 12 December 2026 (M5-02).* `build_tree` returns a `GreenNode`; `TreeSink` and `RowanSink` are deleted. Events are kept: they place trivia in one place.
3. **Generated core kind numbers.** *Done 12 December 2026 (M5-03).* Core kinds are one line each in `core_kinds!`; numbers come from their position. `SyntaxKind::CORE_END` is the one boundary; `PRIVATE_KIND_BASE` is deleted.
4. **Lexer surface.** *Done 12 December 2026 (M5-04).* `Scanner` is private to `chronicle-lexer`; `LEXING.md` has one diagram of `Scanner` (extents) → `Lexer` (token kinds) → parser `Input` (dialect classification) → grammar. `RawToken` and `RawKind` are crate-private too.
5. **Type audit.** *Done 12 December 2026 (M5-04).* Every type on the source-to-view and builder-to-config paths is listed with its reason in [design.md, type audit](design.md#type-audit). `TokenClassification` is deleted; `Name` versus `NodeName` and the `Symbol` re-export are kept until M6 replaces the string links.
6. **Verification in the real workspace.** *Done 12 December 2026 (M5-01).* `cargo test` and `cargo clippy -- -D warnings` pass in the real workspace; Chronicle crates inherit the workspace lints; `BUILD.bazel` files mirror every Cargo test target and apply the same lints; `bazel test //rust/crates/...` passes.
7. **Docs.** *Done 12 December 2026.* Glossary in the parser README and module docs saying why events exist (M5-02); `LEXING.md` pipeline and the [type audit](design.md#type-audit) (M5-04); README crates table and "Try it" for `chronicle-cli` (M5-05).
8. **CLI crate.** *Done 12 December 2026 (M5-05).* The `chronicle` binary lives in the new `chronicle-cli` crate (the binary is still named `chronicle`); `chronicle` is a library facade only. Failures are a small `CliError` enum; only the binary prints. The CLI will depend on catalog, lineage, migrate and lint, so nothing may depend on it.

**Done when:** the public parser API is `parse`, `Parse`, the error types and the dialect re-exports; `TreeSink` is gone; `cargo run -p chronicle-cli -- --check ...` behaves as `chronicle --check` does today; all tests pass unchanged apart from call sites.

## M6 Dialect model v2

**Goal:** defining a new SQL dialect is easy and typed: words and lexing, syntax, lowering to the AST, types and functions. Hybrid model decided; design in [design.md, dialect model](design.md#dialect-model).

1. Keep as data what is a table: lexical options, words, operator precedence, set operators, data types, clause order.
2. Replace the `Rule` interpreter **entirely** with typed Rust hooks against a public parser API (the sqlparser-rs model, but emitting lossless CST); the interpreter is deleted (R14).
3. Remove string links: hooks and private kinds are typed values; expectations use `Expectation`, not prose.
4. One `Dialect` bundle carries the dialect plus its syntax hooks, lowering and function catalog (filled in by M7 and M8).
5. **Done (M6-01, 12 December 2026).** New crate `chronicle-dialects`, one file per dialect: `standard.rs`, `snowflake.rs` (replaces the POC), `sqlite.rs` (moved from `chronicle-sqlite`), `postgres.rs` (minimal, M6-02), then `bigquery.rs`, `duckdb.rs`. Each exports `pub fn dialect() -> Dialect` using only the public API. `--dialect NAME` reads this registry, so `sqlite` becomes selectable from the CLI.
6. User dialects without a Chronicle release: `chronicle_cli::run(registry)`, so anyone can build their own binary with their dialect registered.

**Done when:** the SQLite dialect uses no string names; a new statement, clause and operator are each added with one typed hook; the conformance harness passes for every built-in dialect; a test binary outside the repository registers its own dialect through `chronicle_cli::run`.

**Later step (after several built-in dialects exist and the authoring workflow has been used):** `chronicle --custom ./acme.rs --project ...`, which builds a cached binary from the file on demand; `--custom` also accepts the path of a binary a user built from their own dialect crate, and runs it with the same arguments ([design.md](design.md#using-your-own-dialect-without-waiting-for-a-release)). Building from a `.rs` file needs:

- a Rust toolchain on the machine;
- Chronicle's crates, either published or from a local checkout given by path;
- network access or a warm cargo cache the first time, and a full first compile (later runs reuse the cached binary).

How the user names a local checkout (a flag or an environment variable) is not specified yet; it is decided when this step is designed, and must work offline. Until Chronicle is published, a local checkout is the only source.

If any is missing, `--custom` stops with an error that says which, and points at the prebuilt-binary route.

## Owned AST

**Goal:** a model of what the SQL means, not how it was written. New crate `chronicle-ast`, started in M7-01 (the typed CST views were renamed `chronicle-views`).

- One Rust enum or struct per construct: `Statement`, `Query`, `SetExpr`, `Select`, `TableFactor`, `Join`, `Expr::Binary { op: BinaryOp, lhs, rhs }`, `ObjectName`, `Ident { value, quoted }`, `DataType` (reuse `chronicle-types`).
- Every value carries a `Span` (file and range) but **equality and hashing ignore spans**, so two `a + b` are equal.
- `Visit` and `VisitMut` (visitor traversal and in-place rewrite), as in sqlparser-rs.
- Lowering from the CST never fails: a broken part becomes `Expr::Error(span)` / `Statement::Error(span)`, so editors keep working on bad input.
- Keyword and operator identity are recorded: `BinaryOp::Add`, not the token `+`.
- Dialect private constructs lower through the dialect's lowering hook, either to existing variants (desugaring) or to an `Extension` variant.
- Nothing that changes a result is dropped (join type, `ALL`/`DISTINCT`, null ordering, frames, user casts), so a future planner never needs the CST.
- `Display` prints the AST back as SQL for a target dialect (for autofixes and rewrites).

**Done when:** every core CST construct lowers; `SELECT a + b ... GROUP BY a + b` finds the two expressions equal; a round-trip test lowers every corpus case without panicking; a visitor rewrites every column name in a query.

## Catalog and binder

**Goal:** every name resolved. Design carried from the earlier semantic-analysis plan (in git history).

- `Catalog` trait: `relation(name) -> Lookup<RelationInfo>` with `Found`, `NotFound` and `Unknown(reason)`. Unknown metadata is never an error, only a definite miss against complete metadata is.
- `chronicle-catalog`, its own crate, used by checking, lineage and `chronicle-migrate` and owned by none of them. Data model (no I/O): relations, columns, `DataType`s, and statistics (row count, null fraction, distinct-count estimate, value-frequency skew of likely join keys); schema and aggregates only, never row values.
- **`SchemaChange`**: create, replace, alter, drop or rename, with file, span and sequence position. The catalog turns owned-AST DDL into `SchemaChange` values; `chronicle-migrate` (M9) produces them for migrations; lineage (M10) reads the history.
- **Storage sits behind the `Catalog` trait.** Each source may store and fetch its metadata its own way (in memory for project files; a snapshot file; a lazy, possibly unreachable connector). Listing every relation is the default (user decision, 12 December): catalogs built from project files, snapshots (M11) or connector ingestion (M15, crawled ahead of time the way Amundsen and OpenMetadata do, then refreshed) list everything. Not listing is the exception a catalog opts into, for a live catalog that looks relations up on demand, and it says so rather than returning a partial list. The trait asks for lookup by key, suggestion candidates near a key, and `Catalog::relations`, which returns a `Listing` (`All` or `NotListed`). The in-memory catalog keeps relations in key order (catalog, schema, name) so that ids, output and comparisons between commits are the same on every run.
- **Sources, compared side by side:** a schema snapshot (`pg_dump` output, `structure.sql`), the schema from replaying migrations from empty (M9), project definitions (M7) and connectors (M15). No source is assumed to be the truth, and nothing is applied on top of a snapshot. An object in one source only is taken from it.
- **Drift:** where sources disagree about an object, report it as its own finding naming the sources; disagreeing columns become unknown, so queries using them are `Partial`, not errors.
- **Snapshot reader** (per dialect):
  - skips client meta-commands (`\connect`, `\restrict`) and `COPY ... FROM stdin` data;
  - honours `SET` and `set_config('search_path', ...)`;
  - applies `ALTER TABLE ... ADD CONSTRAINT`, `CREATE SEQUENCE ... OWNED BY` and defaults;
  - reads ownership, `GRANT`, `COMMENT ON` and extensions without changing the schema or reporting findings.

  **Done when** a real schema-only `pg_dump` loads with no findings. Using a snapshot as a migration baseline is an [open question](#q1-can-a-schema-snapshot-be-a-migration-baseline).
- Scopes for queries, CTEs (visibility, `RECURSIVE`, shadowing), `FROM` bindings, correlated subqueries, select-list aliases (where the dialect allows them, including BigQuery's left-to-right alias reuse).
- Name normalisation per dialect (`Fold::Upper | Lower | None`, quoted names case-sensitive). Each dialect declares its `Fold` (M6-02: standard and Snowflake `Upper`, Postgres `Lower`); the binder applies it.
- The **semantic model**: an arena of definitions (tables, columns, CTEs, aliases) and references with typed ids; references point at definitions; the output schema of every query and subquery. This is the graph that lineage and go-to-definition walk, and the public input a third-party planner would start from.
- Results are `Complete`, `Partial(reasons)` or `Unresolved(reasons)`.
- Errors: `UnknownTable`, `UnknownColumn`, `AmbiguousColumn`, `DuplicateCte`, `CteColumnArity`, `DuplicateAlias`, `UnknownQualifier`, `SetOperationArity`, each with secondary labels and suggestions from in-scope names only.

**Done when:** the CTE rules pass on single files with no catalog; table and column resolution passes with an in-memory catalog; `SELECT *` over incomplete metadata is `Partial`, never an error.

## Types

**Goal:** the type of every expression, so `a + b` is known to be, for example, `int64 + int64 -> int64`.

- A function and operator registry per dialect: signatures, return-type rules, implicit casts (coercion), aggregates and window functions. Built-ins declared as data in the dialect; a dialect adds its own.
- Type checking over the bound model; errors such as `NoMatchingSignature`, `CannotCompare`, `NotAnAggregate`.
- Each call and operator in the model points at the signature it resolved to, and implicit casts are recorded, so a later consumer never re-resolves names.
- Unknown types propagate as `Unknown`, never as an error (same rule as metadata).

**Done when:** the standard dialect types a corpus of expressions with known expected types; a dialect adds a function with a signature in one call.

## Relational summary and statistics

**Goal:** the relational facts of each query, written once for every dialect, so lineage and statistics checks do not deal with every syntax form. It is a read-only relational decomposition: logical-plan-shaped facts. What Chronicle does not build is the planner's part: rewrite rules, optimisation, cost, physical choices. The summary is public, so a third-party planner may start from it plus the semantic model ([design.md](design.md#building-a-planner-on-chronicle)).

- Per query (and subquery or CTE): sources read, joins with type and key columns, filters and the source each applies to, output columns with the input columns and expressions each depends on, grouping and aggregates.
- Statistics checks against the catalog: join on a skewed key, filter missing a partition or clustering column, scan-size estimate, cross join on large tables. Reported as warnings with spans; unknown statistics mean no warning, never an error.

**Done when:** the summary is the same for a query written with a CTE, a subquery or a join in `USING` form; a skewed-key join in a fixture produces one warning pointing at the join condition.

**Planner door check:** a test-only crate outside Chronicle turns the summary and semantic model of `SELECT a + b FROM t WHERE c > 1` into a toy `Project(Filter(Scan))` using only public API (see [design.md](design.md#building-a-planner-on-chronicle)).

## Lineage

New crate `chronicle-lineage`. Column-level lineage from the relational summary (each output column → the input columns and expressions it depends on; direct flow separate from columns that only filter or join), then statement- and file-level lineage over a project. Edges to a dropped or renamed column are shown as **broken**, pointing at the statement that dropped or renamed it, when `SchemaChange` history is available (from `chronicle-migrate`, M9): "`orders.amount` dropped in `2025/007.sql`". Without history the edge is broken with "unknown column" only. Exposed as a graph type the CLI and LSP both use.

## Project analysis

Configured by the command line and the library API only (decided 5 December 2026; no config file). See [README, using it](README.md#using-it).

- `chronicle --dialect NAME --project PATH|"SQL"` and `chronicle --custom FILE.rs --project ...`. `PATH` is a folder or repository (every `.sql` file, recursively), or a single file. `--migrations PATH` (M9) can be given alongside.
- An unknown `--dialect` is an error, not a panic (conventions R4): non-zero exit, the list of built-in dialects, and a pointer to the example dialect file to copy for `--custom`.
- The CLI (`chronicle-cli`) dispatches dialect names through the `chronicle-dialects` registry; the same entry point is public (`chronicle_cli::run(registry)`) for people building their own binary.

**Models are not ordered** (decided 5 December 2026). A project holds models and queries; migrations are checked by `chronicle-migrate` (M9). Checking runs in three passes:

1. **Syntax.** Parse every file in parallel; report syntax errors per file. A file with errors still contributes what parsed. Inside one file, statements are read top to bottom: `CREATE TEMP TABLE x ...; SELECT ... FROM x; DROP TABLE x;` works, and `SET search_path` / `USE db` affect the statements after them. This per-file context is tracked in **passes 2 and 3**, not only when references are checked, so `SET search_path = analytics; CREATE VIEW v ...` registers `analytics.v` before other files look it up; it needs no order between files. Unqualified names before any `SET`/`USE` take the dialect's default schema. Temporary tables are local to their file and shadow a permanent table of the same name; Snowflake `TRANSIENT` is not temporary.
2. **Catalog.** Add every definition from every file (`CREATE TABLE/VIEW`, `CREATE ... AS`, functions) to the catalog (M7), alongside the snapshot and replayed migrations when present (compared, not stacked). The columns of a view or `CREATE ... AS` table come from binding its query against the same catalog; a view read by another view is resolved on demand, and a cycle is an error.
   - The same object created in two files (including `CREATE OR REPLACE`) is a "defined twice" error pointing at both.
   - **Schema changes belong to migrations.** Migrations are what the user passes with `--migrations`; nothing is guessed from contents, and a file of plain `CREATE`s is fine in either set. A project file with `ALTER`, `DROP` or `RENAME` on an object it does not define (including one known only from a snapshot or connector) is reported as "schema change in a project file: move it into the migrations set", and those changes are not applied, so schema state stays traceable. Changes to an object the same file defines, anywhere in the file, are allowed and applied top to bottom: temporary tables, and `DROP TABLE IF EXISTS x; CREATE TABLE x ...`. In a project, `CREATE OR REPLACE` is a definition, not a change (in migrations it is a change; see M9).
   - Where the snapshot, migrations and project definitions disagree, drift is reported (M11).
3. **References.** Bind and type every query against the catalog (M7, M8):
   - an unknown table or column is an error, with a second label at the definition, or "no file defines `orders`";
   - when `SchemaChange` history is available, a dropped column tells the whole story: "`orders.amount` does not exist: created in `2024/001.sql`, dropped in `2025/007.sql`", with labels at the select, the create and the drop; a renamed column names its new name as the fix;
   - a type mismatch (`SUM(amount)` where `amount` is `TEXT`) is an error naming both the use and the column's definition;
   - unknown metadata and drifted columns stay `Partial`, never an error.

**Done when:** two model files (`orders.sql`, `revenue.sql`) give the same result whatever order they are listed in; a model reading a column absent from the catalog gets one error with labels at the use and the definition; a project file with `ALTER TABLE orders ...` gets the "move it into migrations" finding; a file with `DROP TABLE IF EXISTS s; CREATE TABLE s ...` does not.

## Editor and lint

Language server: diagnostics, hover (types from M8), go-to-definition (semantic model), completion (scopes and catalog), lineage view. Lint framework in a new crate `chronicle-lint`, over the CST and the semantic model; the full SQL:2023 reserved-word list becomes a lint, not a parse rule.

**Rerun-safety lints** (warnings, on by default for every script, not only migrations). Even one-off scripts should be idiomatic and safe to rerun after a partial failure. This is rerun safety, not rollback. They need only the owned AST. They ship as M13, right before the language server (M14). Each rule can be turned off (`--allow <rule>`), made an error (`--deny <rule>`), or all lints hidden (`--no-lint`); the language server takes the same `LintConfig` as settings. Each warns about a statement that fails when the script runs a second time:

- `DROP TABLE/VIEW/INDEX/SCHEMA` without `IF EXISTS`;
- `CREATE TABLE/VIEW/INDEX/SCHEMA` without `IF NOT EXISTS` (or `OR REPLACE` where the dialect has it);
- `ALTER TABLE ... ADD COLUMN` without `IF NOT EXISTS`, and `DROP COLUMN` without `IF EXISTS`.

A lint fires only where the dialect supports the guard (each dialect declares which `IF [NOT] EXISTS` forms it has), and each carries a fix that inserts the guard. The parser already accepts `DROP TABLE IF EXISTS`, `CREATE TABLE IF NOT EXISTS` and `DROP COLUMN IF EXISTS`. A later idea: a lint for statements that cannot run inside a transaction (Postgres `CREATE INDEX CONCURRENTLY`).

## Connectors

`chronicle-auth` (the only crate that handles credentials, read from the user's environment) and one connector crate per source (Postgres, BigQuery, Athena, Iceberg, Bigtable) behind one trait, filling the catalog with schemas and statistics (including join-key skew), never row values. Each new dependency and any credential use needs approval.

## Migrations

New crate and binary `chronicle-migrate`, built on Chronicle's public crates and concerned with migrations only. Needs M6 (`chronicle-dialects`, for `--dialect`), the owned AST, binder and catalog from M7, and types from M8; it does not need project analysis. The `chronicle-migrate` binary accepts built-in dialects only and has no `--custom`; custom dialects run migrations through `chronicle --custom ... --migrations ...` or their own `chronicle_cli::run` binary. It keeps no schema afterwards: it validates against a temporary running state built from catalog types and outputs an ordered list of `SchemaChange` values for the catalog (M7) and lineage (M10). The CLI calls it for `--migrations`. Its own binary does only what the crate does (validate migrations), for repositories with nothing else to check; `chronicle` stays the one entry point that combines everything.

- **Order by version, not by spelling:** `V2` before `V10`, `2024/` before `2025/`, then top to bottom within a file.
- **Each statement is checked against the state at its step**, so a migration that reads a column before a later one drops it is valid.
- **A drop that breaks an earlier migration's view** is flagged at the drop.
- **File kinds:** Flyway `V` (versioned), `R` (repeatable, applied after versioned) and `U` (undo); golang-migrate `.up.sql`/`.down.sql`; dbmate `-- migrate:up` / `-- migrate:down` sections. Down and undo files are outside the forward sequence.
- **`CREATE OR REPLACE` is a change here:** on an existing object it produces `SchemaChange::Replace` and updates the running state, so `V1` creating a view and `V2` or an `R__` file replacing it do not conflict. A plain `CREATE` of an existing object is an error. Repeatable (`R__`) migrations run after all versioned ones, in name order, against the state the versioned ones leave.
- Migrations replay from an empty schema. If they start from an existing database (a Flyway baseline), tables no migration created are `Partial`, not errors. Starting the replay from a snapshot instead is an [open question](#open-questions), not part of M9 until it is decided.

**Done when:** the fixture `2024/001.sql` (create `orders` with `amount`), `2024/002.sql` (a view reading `orders.amount`), `2025/007.sql` (drop `amount`) gives no error on `002`, flags the drop in `007` as breaking `002`'s view, and a model selecting `orders.amount` gets one error naming the create and the drop.

## SQL that needs special handling

| Case | Rule | Where |
|---|---|---|
| Placeholders (Flyway `${x}`, psql `:var`) | Opaque tokens. The style is chosen by a CLI option and passed to the lexer settings for that run (it belongs to the tool, not the dialect; psql `:var` collides with `:name` parameters). A placeholder where SQL syntax is expected is reported as "can't check here". `--placeholder name=value` supplies values. Jinja control flow is out of scope. | lexer options, CLI |
| Function bodies | `LANGUAGE sql` and `BEGIN ATOMIC` bodies are checked as SQL. Procedural bodies (`plpgsql` and similar) are consumed as one unchecked unit; checking the SQL inside them comes later. Non-SQL languages are opaque. Top-level scripting (BigQuery, Snowflake, T-SQL) is part of those dialects' grammars. | M6 hooks, M7 |
| Dynamic SQL | Three tiers. A constant `EXECUTE` string is fully checked: a dialect hook marks SQL-holding strings; the string is unescaped with the dialect's rules, keeping a map back to source bytes; it is parsed as a separate tree attached to the string token (the file's CST is untouched), with a depth limit; errors are mapped back into the quotes; it is checked against the catalog with `?`/`$n` matched to `USING` arguments; DDL inside it is a schema change. Constants joined with run-time parts are checked with the run-time parts as placeholders. A bare variable is reported as unchecked. Snowflake and BigQuery top-level `EXECUTE IMMEDIATE` first; Postgres `EXECUTE` lives in PL/pgSQL bodies, so it waits for procedural-body checking. Diagnostics may show SQL inside the string, but literals inside it stay hidden (conventions R10). | M6 hooks, M7 |
| Schema snapshots (`pg_dump`, `structure.sql`) | Compared with migrations and project definitions, never stacked under them; disagreements are drift. A per-dialect reader skips meta-commands and `COPY` data, honours `SET`/`search_path`, applies constraints and sequences, and ignores ownership, grants and comments. | M11 |
| Temporary tables | Scoped to their file; shadow a permanent table of the same name. Snowflake `TRANSIENT` is not temporary. | M7 |

## Open questions

Not decided. Each needs further investigation and a decision with the project owner before any milestone builds it. Until then the current rule stands.

### Q1. Can a schema snapshot be a migration baseline?

**Status: open, needs investigation and clarification.** Current rule meanwhile: migrations replay from an empty schema, and a snapshot is only compared with the result (drift), never used as a starting point.

**The question.** Many projects do not start their migrations from an empty database. Flyway's `baseline` marks an existing database as "version N"; teams squash old migrations into a dump; Rails apps load `structure.sql` instead of replaying years of migrations. In these cases the replay needs a starting schema, and a snapshot is the obvious source. The difficulty is that a dump does not say *when* it was taken, so Chronicle cannot tell whether a migration is already in it. Applying a migration that is already in the dump would apply it twice: `CREATE TABLE` fails, `DROP COLUMN` finds nothing.

**Usage examples to work towards.** These are candidates to evaluate, not decided syntax. Every flag name here (`--baseline`, `--baseline-version`, `--snapshot`) is a placeholder; how a snapshot is passed at all is not settled either.

```sh
# 1. Flyway baseline: the database was adopted at version 5; migrations V6 onwards exist.
#    The dump was taken at version 5, so replay starts from it and applies V6+.
chronicle-migrate --dialect postgres --migrations db/migration \
  --baseline schema_v5.sql --baseline-version 5

# 2. Squashed history: old migrations were replaced by one dump; new ones continue in 2025/.
#    Everything in 2025/ is newer than the dump.
chronicle-migrate --dialect postgres --migrations migrations/2025 --baseline squashed_2024.sql

# 3. Rails: structure.sql ends with INSERT INTO schema_migrations (version) VALUES (...),
#    which lists the migrations already applied. Chronicle could read the version list
#    and skip those migrations, with no extra option.
chronicle-migrate --dialect postgres --migrations db/migrate --baseline db/structure.sql

# 4. Today's behaviour, for comparison: the snapshot is the current database and is
#    only compared with the replay. No baseline.
chronicle --dialect postgres --migrations migrations --snapshot prod_schema.sql --project models
```

**To investigate before deciding:**

- Which tools record the applied version inside the dump? Rails `schema_migrations` does. What about Flyway's `flyway_schema_history` in a `pg_dump`, Django, Alembic's `alembic_version`, and golang-migrate's `schema_migrations`? If the version is usually there, example 3 could work for all of them without `--baseline-version`.
- Is `--baseline` (a starting point) clearly different from `--snapshot` (a comparison) to users, or are two flags for "a dump file" confusing? Could one flag infer the role from whether a version is known?
- What happens when a migration at or below the baseline version is edited later? Is it ignored, or flagged?
- Does a baseline change drift reporting? Should the replayed result still be compared with a separate current snapshot?
- Is this needed for dialects without a dump format (BigQuery, Snowflake), or only Postgres and MySQL?

**Done when (for the decision):** each example above has an agreed behaviour or is rejected with a reason, and the result is recorded in [decisions.md](decisions.md).

## Known gaps carried forward

- A reference that matches a table only by assuming the session's database or schema (`prod.analytics.orders` against `CREATE TABLE analytics.orders`) passes silently today. Decided (user, 12 December): the environment is always stated and every catalog and checked project is fully qualified (M7-07), which removes this case. Until then it is unreported. A catalog that does not list its relations can still leave a lookup unknown; how to report that is open.
- A project often reads tables that other projects define (`prod-looker` builds on `prod-analytics` and `prod-machinelearning`), so checking one project's files alone reports those tables as unknown. Open, with M7-07: see the note there.
- A dialect cannot remove a standard expression form (`STRUCT(..)`, `DATE '..'`).
- SQLite example lacks `INSERT OR REPLACE`, `ON CONFLICT`, `WITHOUT ROWID`, `@name`/`$name` parameters.
- The lexical reference for standard SQL (number, identifier, quote and comment rules) is not chosen; current rules are provisional (`LEXING.md`).
- Corpus acceptance counts are stale; rerun the report before quoting them.
- The standard grammar accepts PostgreSQL's `x::type` cast in every dialect, and `$` is a word character everywhere, so `$a$x$a$` is a valid name outside Postgres and Snowflake. Neither is standard SQL; gate them when the operator table and lexical options are reshaped (M6-04).
- The catalog has no statement order yet: `DROP TABLE t; CREATE TABLE t ...` in one project gives two definitions of `t`, so references are `Ambiguous` rather than resolving to the later one; `SchemaChange` sequence positions and `DROP` come with M7-02.
- A query with a `WITH` clause (at top level and after `CREATE TABLE ... AS`) is reported as not checked until CTE scopes arrive with M7-04; without this, every CTE name would be reported as an unknown table.
- A query with a set operation (`UNION`, ...), a subquery in `FROM` and a subquery anywhere else in a `SELECT`, at top level or after `CREATE TABLE ... AS`, is reported as not checked, so their tables are not checked until M7-04.
- Syntax a dialect adds (Snowflake's `QUALIFY` and `@stage`) is reported as not checked, by dialect and construct name, until the dialect declares lowering hooks (M6-03/M6-04).
- In a `CREATE TABLE` column list, `REFERENCES` targets are bound; `DEFAULT` and `CHECK` expressions are reported as not checked (M7-03/M8), and column types are kept as written until M8. `GENERATED ... AS (..)` columns do not parse yet.
- Dialect-added syntax is found by node kind: a dialect construct that reuses a core role's kind (for example a dialect join, statement or expression form) is not reported as not checked, and two constructs sharing a kind are both named after the first. Dialect operators are covered only as part of the expression they sit in. Typed hooks with their own kinds and lowering remove this (M6-03, M6-04).
- `INSERT`, `UPDATE`, `DELETE` and `MERGE` are reported as not checked, so the tables they write and read are not checked until M7-08.
- SQLite has no `Fold` of its own: names are case-insensitive and kept as written, which `Fold::Upper` matches for comparison but not for display. Its static default schema therefore keys as `MAIN`, not `main`.
- `CREATE VIEW` is not in the catalog yet: only `CREATE TABLE` lowers to `CreateTable` (views are reported as not checked), so a query reading a view reports a false unknown table until views enter the catalog (M7-05).
- `chronicle --project` takes one file or SQL text; a directory is `CliError::ProjectDirectory` until M7-02 (`SCAFFOLD(M7-02)`).
