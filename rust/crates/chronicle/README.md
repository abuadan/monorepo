# Chronicle

Chronicle is a SQL compiler front end, written in Rust. It reads SQL in any dialect and tells you, before anything runs, whether it is correct, what it means and where its data comes from, and it says plainly when it cannot know. It is both a **library** (crates you build on) and an **application** (the `chronicle` binary, and later a language server).

Chronicle is the bottom layer: it understands SQL, and other tools are built on it the way programs are built on Rust (D1). Its core holds only what understanding and checking SQL needs; rule families, comparison between environments, migrations and editor support are crates on top that use the same public API anyone can (D22). Decision numbers such as D1 refer to [decisions.md](decisions.md).

## What it is for

1. **SQL checked before it runs.** Every table, column and expression in a project is resolved and typed, and problems are reported the way the Rust compiler reports them: exact spans, several labels, suggested fixes. Where Chronicle cannot know something, such as a table defined nowhere it can see, it says *unknown*, gives the reason and how to fix it, and never reports it as wrong (D10).
2. **Building blocks for tools.** A lossless syntax tree for formatters and editors, an owned AST for anything that reasons about meaning, and a semantic model that says what every name and expression means and what each statement does to rows (D28).
3. **A catalog of what your databases hold.** Objects, their columns, types and constraints, their lineage (what feeds what) and, if you ask for them, statistics, per environment, each fact recording how it is known (D26, D30).
4. **Checks, comparison and migrations on top.** Rules beyond correctness (habits, data safety, locking), comparison of environments and builds (drift, renames, orphans), and migration sequences checked in order.
5. **New dialects are cheap.** A dialect is written against a public API, as a module or its own crate, with no fork and no parser to write (D74).

**Not goals.** Chronicle does not plan or optimise queries: it says what is true, and an optimiser decides what is better (D14); its semantic model is complete and public so others can build a planner on it. Chronicle never changes a database: it checks, compares and plans schema changes, and runners apply them (D65).

### Who uses it

| User | Uses Chronicle to |
|---|---|
| Analytics or data engineer | check a SQL project before running it, see lineage and drift, get editor help |
| Tool author (linters, formatters, catalogs) | read the syntax tree, AST or semantic model of any dialect |
| SQL dialect or engine author | define a dialect; build a planner or engine on Chronicle's semantic model |

## Today

The parser builds a lossless syntax tree, recovers from errors and lets a dialect add syntax through typed hooks at ten places, as its ANSI dialect does for its constructs, beside tables for operators and types, but it accepts only part of real SQL. Measured on 23 December 2026 over 615 statements harvested from sqlparser-rs's test suites, counting a statement as accepted when it parses without a diagnostic:

| Upstream file | Parsed with | Accepted |
|---|---|---|
| Postgres | `postgres` | 80 of 207 |
| Snowflake | `snowflake` | 29 of 278 |
| BigQuery | `ansi` (no dialect yet) | 2 of 40 |
| Databricks | `ansi` (no dialect yet) | 5 of 45 |
| Hive | `ansi` (no dialect yet) | 6 of 45 |
| All | | 122 of 615 |

Everyday Postgres such as `ON CONFLICT`, `DISTINCT ON`, `ILIKE` and `RETURNING *` does not parse yet. [conventions.md](conventions.md) ("Verify") has the command that measures these again.

Name checking has started: an owned AST, a catalog and a binder report unknown tables. Columns, types, project descriptions, lineage and everything on top are not built yet; [roadmap.md](roadmap.md) says where things stand and what comes next.

The `chronicle-cli` package builds the `chronicle` binary. To use a dialect of your own, build your own binary: a `main` that adds the dialect to the built-in ones, `Registry::builtin().with(acme::dialect())?`, and passes the registry to `chronicle_cli::run` accepts `--dialect acme` and otherwise behaves as `chronicle` ([design.md](design.md#your-own-dialect-without-a-release); the `acme-dialect` crate is an example).

From `rust/`:

```sh
cargo run -p chronicle-cli -- parse --sql "SELECT t.a + b FROM t"        # print the CST of some SQL
cargo run -p chronicle-cli -- parse path/to/sql                          # the CST of a file, or of every .sql file under a folder
cargo run -p chronicle-cli -- check path/to/sql more.sql                 # every syntax diagnostic, in files and folders
cargo run -p chronicle-cli -- check path/to/sql --short                  # one line per diagnostic
cargo run -p chronicle-cli -- check path/to/sql --dialect postgres       # built-in: ansi (ANSI SQL, the default), postgres, snowflake, sqlite
cargo run -p chronicle-cli -- project --dialect postgres crates/chronicle-cli/tests/fixtures/postgres/unknown_table.sql
```

Every command takes `--sql TEXT` in place of a path. It exits 0 when it finds no problem, 1 when the SQL has problems, and 2 when it could not do its whole job: a usage error, an unknown dialect, or a path it could not read, whatever else it found.

SQL that a dialect is known not to read yet is not called a syntax error. It gets a warning, which changes no exit code and which the summary counts apart:

```text
$ chronicle check orders.sql --dialect postgres
warning[chronicle::parse::not_supported_yet]: `FOR UPDATE` is not supported yet in the `postgres` dialect
 --> orders.sql:1:17
  |
1 | SELECT a FROM t FOR UPDATE
  |                 ^^^^^^^^^^
  = note: the rest of this statement was not checked; the SQL may be valid

checked 1 file(s): 0 error(s), 1 not supported yet, 0 unreadable
```

Postgres, SQLite and Snowflake each list what they are known not to read yet: in Postgres, for example, `ON CONFLICT`, `ALTER TABLE ONLY`, `LATERAL` and the row-locking clauses. Anything else that does not parse is a syntax error, also where the database accepts it, such as a function call in `FROM`.

The last command above checks one file for unknown tables (`project` takes one file or `--sql`; folders come with M21):

```text
error[chronicle::bind::unknown_table]: no table named `order_lines`
 --> crates/chronicle-cli/tests/fixtures/postgres/unknown_table.sql:2:15
  |
2 | SELECT * FROM order_lines;
  |               ^^^^^^^^^^^ not in the catalog
  = note: `order_lines` was read as `public.order_lines`; postgres uses schema `public` when a name has none
```

The note shows behaviour that is going away: Chronicle will never assume `public`; it will use the search path you state (D50, M21).

## How a project will be checked

*Planned.* Each part links to the design that explains it.

**Describe the project once.** A `chronicle.toml` at the project root says where your SQL runs and which files go where ([design.md](design.md#project-description)):

```toml
[project]
name = "analytics"
default_env = "dev"

[[files]]
path = "models/**"
engine = "warehouse"

[[files]]
path = "migrations/**"
engine = "warehouse"
migrations = "flyway"

[env.dev.engines.warehouse]
dialect = "postgres"
version = "16"
database = "analytics_dev"
search_path = ["analytics"]
```

```sh
chronicle --env dev                 # check the project against dev
chronicle --env prod --format sarif # the same against prod, for CI code scanning
```

**Models are checked together, in any order.** A file can be correct on its own and broken in context: `orders.sql` creates a table and `revenue.sql` reads `orders.amount`. Drop `amount` from `orders.sql` and `revenue.sql` breaks, which no single-file check can see. Chronicle binds every file against everything the project defines, whatever the file order, and reports the broken reference with a second label pointing at `orders.sql`.

**Migrations are checked in order.** Files under a `migrations` folder rule are ordered by their tool's rules, placeholders filled per environment, and each statement checked against the schema at that step ([design.md](design.md#migrations)). A model that reads a dropped column gets "`orders.amount` does not exist: created in `V1__init.sql`, dropped in `V7__orders.sql`". A project file that alters or drops an object it does not define is asked to move that change into the migrations (D89).

**What exists outside the project arrives as SQL.** Tables defined elsewhere are declared in generated SQL files, refreshed explicitly from a database and committed, so CI works offline ([design.md](design.md#sources-and-ingestion)). Where a database disagrees with the project, comparison says whether a repository change explains it (*pending*, such as an unapplied migration) or nothing does (*drift*) (D34).

**Findings come with fixes, and you choose how strict to be.** Every rule can be switched off, made a warning or made an error, in `chronicle.toml` or with `--allow` and `--deny`. A finding you accept is marked next to the SQL with a reason:

```sql
-- chronicle: expect(habits.select-star, reason = "exploratory view, columns change weekly")
CREATE VIEW scratch.events AS SELECT * FROM raw.events;
```

## How it works

```text
text ──lex──► tokens ──parse──► CST ──lower──► owned AST ──bind──► semantic model ──► catalog
                                     (dialect                       names, types,       facts per
                                      hooks)                        operator tree       environment
                                                                                           │
             checks mechanism and correctness rules ◄──────────────────────────────────────┘
                                     │
   on top: chronicle-lint · chronicle-inspect · chronicle-migrations · chronicle-cli · language server
```

Dialect differences end at lowering; everything above it is written once for every dialect (D21). Each crate's aim and limits are in the [crate map](design.md#crate-map).

## Documents

| File | Read it for |
|---|---|
| [decisions.md](decisions.md) | every standing decision, numbered D1 to D93 |
| [design.md](design.md) | how Chronicle is built and why: the crate map, the structures, the dialect model, the catalog, checks and comparison |
| [roadmap.md](roadmap.md) | what is built, the milestones, open questions and known gaps |
| [GLOSSARY.md](GLOSSARY.md) | the terms Chronicle uses |
| [conventions.md](conventions.md) | how work is done: tests, verification, writing |
| [`chronicle-lexer/LEXING.md`](../chronicle-lexer/LEXING.md) | how SQL text becomes tokens |
| [`chronicle-language/KEYWORDS.md`](../chronicle-language/KEYWORDS.md) | the keyword list and reserved words |
| [`chronicle-parser/README.md`](../chronicle-parser/README.md) | the grammar, recovery and tree building |
| [`chronicle-benchmark/README.md`](../chronicle-benchmark/README.md) | the corpus, reports and benchmarks |

## Licence

Chronicle is offered under the GNU Lesser General Public License, version 3 only: [COPYING.LESSER](../../COPYING.LESSER), which builds on the GNU General Public License, version 3 ([COPYING](../../COPYING)). It covers everything under `rust/`, except the SQL that `chronicle-benchmark` copies from other projects, which keeps [its sources' licences](../chronicle-benchmark/corpus/licenses). The rest of the repository has its own licence. The decision is D92.
