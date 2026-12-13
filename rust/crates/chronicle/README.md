# Chronicle

Chronicle is a SQL compiler front end, written in Rust: it reads SQL in any dialect and tells you, before anything runs, whether it is correct, what it means, and where its data comes from. It is both a **library** (crates you build on) and a **standalone application** (the `chronicle` binary, and later a language server).

## What Chronicle is for

1. **SQL is checked at compile time.** Parse any dialect losslessly with exact source locations, resolve every table and column against a catalog, type every expression, and report problems the way the Rust compiler does: precise spans, several labels, suggested fixes.
2. **A CST and an owned AST for tools.** The lossless syntax tree serves formatters, linters and the language server; the owned AST (Rust enums with equality and visitors) serves anything that reasons about meaning.
3. **A catalog of metadata.** Tables, columns and types, plus statistics (row counts, null fractions, distinct counts, join-key skew), filled from your project and, later, from your databases.
4. **Lineage.** Column-level lineage from each output column back to its sources, across a whole project.
5. **New SQL dialects are cheap.** Someone building a new SQL dialect defines it on Chronicle (one Rust file) without forking it and without writing a parser.

**Not a goal: logical planning or optimisation.** Chronicle does not implement a planner and does not need one. Its design keeps the door open for others: the semantic model is complete, typed and public, so a dialect or engine author can build their own planner on Chronicle (see [design.md](design.md#building-a-planner-on-chronicle)).

### Who uses it

| User | Uses Chronicle to |
|---|---|
| Analytics or data engineer | check a SQL project before running it, see lineage and statistics warnings, get editor help (application, LSP) |
| Tool author (linters, formatters, catalogs) | read the syntax tree, AST or semantic model of any dialect (library) |
| SQL dialect or engine author | define a dialect; later, build their own planner or engine on Chronicle's semantic model (library) |

### Using it

**Today** (parsing, syntax checking, and unknown-table checking of one file or one piece of SQL):

```sh
chronicle --query "SELECT t.a + b FROM t"             # print the CST of some SQL
chronicle --compile path/to/sql                       # print the CST of a file, or every .sql file under a folder
chronicle --check path/to/sql                         # every syntax diagnostic; non-zero exit on error
chronicle --check path/to/sql --short                 # one line per diagnostic
chronicle --check path/to/sql --dialect postgres      # dialects today: standard (default), postgres, snowflake, sqlite
chronicle --dialect postgres --project query.sql           # a single file: syntax errors and unknown tables
chronicle --dialect sqlite   --project "SELECT 1"            # raw SQL in quotes
```

**Planned** (the commands below do not exist yet; see [roadmap.md](roadmap.md)):

```sh
chronicle --dialect bigquery --project ~/code/bq_project     # a folder or whole repository: every .sql file
chronicle --dialect postgres --migrations ~/code/migrations --project ~/code/models
chronicle --custom ./new_dialect.rs --project some_folder/   # a dialect you wrote, not built in
chronicle-migrate --dialect postgres --migrations ~/code/migrations   # migrations alone, e.g. a migrations repo's CI
```

`chronicle` is the one entry point and accepts everything. `chronicle-migrate` is a small binary that does only what its crate does (validate migrations), for projects that have nothing else to check. It takes built-in dialects only; with a custom dialect, use `chronicle --custom ... --migrations ...`.

`--project` takes a folder, a repository, a single file or quoted SQL. `--dialect` picks a built-in dialect; an unknown name stops with an error that lists the built-in dialects and points at the example for writing your own, which you then pass with `--custom`. `--placeholder name=value` will supply values for templated SQL (`${x}`). You can also write your own Rust program using Chronicle as a library.

**Models are checked together, in any order.** A file can be correct on its own and still be broken in context: `orders.sql` creates a table, `revenue.sql` reads `orders.amount`. If someone drops `amount` from `orders.sql`, `revenue.sql` breaks, which no single-file check can see. Chronicle checks a project in three passes, and the order of files does not matter:

1. every file must be valid SQL;
2. every table and view defined in any file goes into the catalog;
3. every query is checked against that catalog: `orders` exists, it has a column `amount`, and `amount` has a type that fits how `revenue.sql` uses it (an `int` or `numeric` if it is summed).

The broken reference in `revenue.sql` is reported with a second label pointing at `orders.sql`.

**Migrations are ordered, and handled separately.** Migrations are the files you pass with `--migrations`; Chronicle does not guess which files are migrations. `chronicle-migrate` puts them in version order (`V2` before `V10`, `2024/` before `2025/`) and checks each statement against the schema at that step. Its changes feed the catalog and lineage, so a model selecting a dropped column gets "`orders.amount` does not exist: created in `2024/001.sql`, dropped in `2025/007.sql`", and lineage shows that edge as broken.

A project file that alters, drops or renames an object it does not define gets a finding asking you to move that change into your migrations, because otherwise the schema's history cannot be traced. A file may freely change objects it defines itself, so `DROP TABLE IF EXISTS staging; CREATE TABLE staging ...` stays a project file. A file of plain `CREATE`s is fine in either place.

**Snapshots and drift.** A schema dump (`pg_dump`, `structure.sql`) describes what the database looks like now. Chronicle compares it with the schema the migrations produce and the objects the project defines; it never applies migrations on top of it. Where they disagree, Chronicle reports the drift and treats the disagreeing columns as unknown until it is fixed.

Chronicle also warns about statements that fail when a script runs twice, such as `DROP TABLE` without `IF EXISTS`, in every script, not only migrations.

## How it works

```text
source text
  │  lexer           bytes → tokens (dialect lexical options: quotes, escapes, parameters, operators)
  ▼
  │  parser          tokens → lossless CST (every byte, comments, exact spans); never gives up on bad input
  ▼
CST ───────────────► formatting, linting, editor features (need layout and comments)
  │  lowering        CST → owned AST (meaning only; equality; visitors)                 [planned]
  ▼
AST
  │  binder          names → catalog objects; scopes; types of every expression       [planned]
  ▼
semantic model ────► validation (unknown table/column, ambiguity, types), go-to-definition
  │  summarise       per query: sources, joins, filters, column dependencies           [planned]
  ▼
relational summary ► column lineage, statistics checks (join skew, partition filters)  [planned]
                     (a third-party planner may start from the summary and semantic model)
```

Each layer is its own crate and each is useful alone. See [design.md](design.md) for why the layers are shaped this way.

## Crates

| Crate | Purpose | State |
|---|---|---|
| `chronicle-authoring` | the dialect-writing API: the builder, the syntax vocabulary, `parse` and the render functions | done |
| `chronicle` | top-level facade library: re-exports `chronicle-authoring` with the AST, catalog, binder and built-in dialects; no binary | done for parsing and checking |
| `chronicle-cli` | the `chronicle` binary (`--query`, `--compile`, `--check`, `--project`) and `CliError`; later `chronicle_cli::run(registry)`: one entry point for parsing, checking, catalog, lineage, migrations and linting | done for parsing and checking; `--dialect` reads the `chronicle-dialects` registry; `run(registry)` planned (M6) |
| `chronicle-source` | `FileId`, `Span`, `LineIndex` (line/column and LSP UTF-16 positions), `SourceMap` | done |
| `chronicle-lexer` | scanner and lexer, `LexicalConfig`, `Symbol` | done |
| `chronicle-syntax` | `SyntaxKind` and the Rowan tree types | done |
| `chronicle-dialect` | dialect definition: builder, keywords, operator table, clause order, types, extensions | done; typed hooks replace the rule interpreter in M6 ([design.md](design.md#dialect-model)) |
| `chronicle-parser` | grammar, recovery, events, tree building, parse errors | done |
| `chronicle-views` | typed read-only views over the CST | done |
| `chronicle-ast` | owned AST: `Statement`, names, `lower(&Parse, FileId)`; only `CREATE TABLE` and queries over tables so far | started (M7-01) |
| `chronicle-types` | logical data types (`DataType`) | done |
| `chronicle-diagnostics` | one diagnostic model and Rust-style renderer | done |
| `chronicle-dialect-testing` | fixture-based conformance harness for dialect authors | done |
| `chronicle-dialects` | built-in dialects, one file each, using only `chronicle-authoring` (`standard.rs`, `postgres.rs`, `snowflake.rs`, `sqlite.rs`), and the `Registry` that `--dialect` reads; `sqlite.rs` is the example to copy | done for `standard`, minimal `postgres`, `snowflake` (a small wiring example) and partial `sqlite` |
| `chronicle-catalog` | `ObjectKey`, the `Catalog` trait, `InMemoryCatalog`, `SchemaChange`; later columns, types, statistics, sources compared side by side, drift | started (M7-01: relations only) |
| `chronicle-binder` | resolves names against a catalog into a `Model`; `BindError` with diagnostics | started (M7-01: unknown tables) |
| `chronicle-lineage` | column-level lineage graph | planned (M10) |
| `chronicle-lint` | lint rules, including rerun-safety lints | planned (M13) |
| `chronicle-migrate` | crate and binary: migrations in version order, output as `SchemaChange` values | planned (M9) |
| `chronicle-benchmark` | corpus, reports and Criterion benchmarks | done |

## Status (12 December 2026)

The **parser half is complete** (milestones M0 to M4 in [roadmap.md](roadmap.md)): a lossless, recovering parser for queries, DML and DDL; expressions with dialect-defined precedence; dialects defined outside the parser; Rust-style diagnostics; `chronicle --check`. **Meaning has started (M7-01):** an owned AST, an in-memory catalog and a binder report unknown tables through `chronicle --project`. There is no column resolution, type checker, lineage or LSP yet. That is the roadmap from here.

Try it:

The `chronicle-cli` package builds the `chronicle` binary, so installed or built, you type `chronicle --check ...`.

```sh
cargo run -p chronicle-cli -- --query "SELECT t.a + b FROM t"        # print the CST
cargo run -p chronicle-cli -- --check path/to/sql --dialect standard # every diagnostic, non-zero exit on error
cargo run -p chronicle-cli -- --dialect postgres --project crates/chronicle-cli/tests/fixtures/postgres/unknown_table.sql  # unknown table `order_lines`, exit 1
```

## Documents

| File | Read it for |
|---|---|
| [roadmap.md](roadmap.md) | milestones, what is done, what is next, known gaps |
| [design.md](design.md) | architecture, glossary, why each layer exists, the dialect model proposal, answers to design questions |
| [decisions.md](decisions.md) | dated record of settled decisions and what was dropped |
| [conventions.md](conventions.md) | API and error rules (R1 to R14), testing and verification rules |
| [../chronicle-lexer/LEXING.md](../chronicle-lexer/LEXING.md) | the lexer contract |
| [../chronicle-dialect/KEYWORDS.md](../chronicle-dialect/KEYWORDS.md) | where the keyword lists come from |
