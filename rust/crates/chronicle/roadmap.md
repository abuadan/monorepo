# Chronicle roadmap

When each part of Chronicle gets built, and where things stand. What Chronicle is for is in [README.md](README.md); how it is built and why is in [design.md](design.md); the rules are numbered in [decisions.md](decisions.md). Every milestone follows [conventions.md](conventions.md): tests first, delete what is replaced, verified with Cargo and Bazel. Work is tracked as tickets in `.scratch/chronicle-mNN-*/` (`spec.md` plus `issues/NN-slug.md` with `Blocked by` lines; see `docs/agents/issue-tracker.md`).

## Where we are

**Built and verified** (M0 to M5, M6-01, M6-02, M7-01, M20-01, M20-02, M20-04 to M20-06, M20-08 to M20-19, M20-22 to M20-29; tickets in `.scratch/chronicle-archive/`):

- the parser: a lossless Rowan CST with UTF-8 byte spans; a two-stage lexer configured by `LexicalConfig`; a recursive-descent grammar with a Pratt expression parser reading the dialect's operator levels; queries, set operations, CTEs, joins, windows, DML and DDL; multi-statement files with recovery, including after stray punctuation;
- dialects assembled in `chronicle-authoring` with `Dialect::builder` from language data (`chronicle-language`) and a `Syntax` the parser validates, with no default base and typed syntax hooks at ten places; `chronicle-dialects` with ANSI built from hooks (`ansi`), and Postgres, SQLite and a small Snowflake, which extend nothing; the conformance harness in `chronicle-dialect-testing`;
- typed CST views, one diagnostic model with suggestions, `chronicle check`, and `chronicle_cli::run` for a binary with dialects of its own;
- the owned AST of queries and of the statements `ansi` parses, with a node and an effect for the other core statements, visitors and written equality; every part of a query no analysis reads is counted as not checked, and so is every other statement but `CREATE TABLE`, which is bound in part;
- the first catalog and binder: table references in one file or piece of SQL resolve against the tables it creates, with `ObjectKey`s, names compared by folded parts, and "did you mean" help.

**Parse coverage** is partial. Measured on 23 December 2026 over the sqlparser-rs corpus (D86), a statement being accepted when it parses without a diagnostic: Postgres 80 of 207 (`postgres`), Snowflake 29 of 278 (`snowflake`), and, parsed with `ansi` until they have dialects, BigQuery 2 of 40, Databricks 5 of 45 and Hive 6 of 45; 122 of 615 in all. Over the frozen corpus of real-world Postgres (M20-18), 1,405 of 1,945 statements parse (72.2%), up from M20's starting point of 780 (40.1%); its floor is 95%. `ON CONFLICT`, `DISTINCT ON`, `ILIKE` and `RETURNING *` do not parse in Postgres yet. [conventions.md](conventions.md) ("Verify") has the command that measures these again.

**Verification** (the rule is in [conventions.md](conventions.md)) was met in the real repository workspace with Rust 1.100.1 (checked 24 December 2026):

- `cargo build --locked --all-targets`: no warnings; `rust/Cargo.lock` is current.
- `cargo test --locked`: 1,172 tests in 68 test binaries (unit, integration and doc tests) pass.
- `cargo clippy --locked --all-targets -- -D warnings`: clean, with the workspace lints inherited.
- `cargo doc --locked --no-deps`: no warnings.
- `bazel test //rust/crates/...`: 53 test targets pass, with clippy and the same lints. They cover everything Cargo runs.

Known gap: Bazel's clippy check does not cover `cargo_build_script` targets (`chronicle-language/build.rs`); `cargo clippy` does.

Re-run before quoting these counts.

**Where the code differs from the decisions.** Each is fixed by the milestone named.

| Today | Decided | Fixed in |
|---|---|---|
| Snowflake's `QUALIFY` and `@stage` go through a `Rule` interpreter linked by name strings | typed hooks (D73) | M20 (03) |
| in `ansi`, a word is blocked as a name everywhere or nowhere; in every dialect but Postgres, an alias without `AS` is decided by the keyword's class | a dialect says where each word may be a name (D73, D82) | M20 (no ticket yet) |
| the parsing functions `ansi`'s hooks are built from are private to `chronicle-dialects` | public, for a dialect in any crate (D74) | M20 (03) |
| valid SQL a dialect is known not to read is reported as a syntax error | reported as not supported yet (D93) | M20 (31) |
| an operator means the same in every dialect | a dialect says where its own differs (D73) | M20 (33) |
| there is no `Lowering`: lowering has no dialect hooks | `Lowering` in the AST layer, owned by dialect hooks (D21, D90) | M20 (07) |
| missing name levels filled from dialect defaults (`public`, `main`) or `Qualifier::SessionDefault` | a stated, layered resolution context; nothing assumed (D46, D48, D50) | M21 |
| `chronicle project` takes one file or `--sql` text; no folders, no project description | `chronicle.toml` and one environment per run (D49, D52) | M21 |
| the binder reads the catalog | binding reads only semantic models; the catalog builds on them (D29, D30) | M22 |
| `SchemaChange` has only `Create`; a file's `DROP` then `CREATE` gives two definitions | statements apply top to bottom within a file (D79, D89) | M22, M24 |
| queries with `WITH` are reported as not checked | CTE scopes bound | M22 |
| `chronicle-types` is a closed `DataType` | an open type mechanism (D4 to D6) | M23 |

## Milestones

Numbered from M20 so they never collide with the archived M0 to M15 (D70). Each ends with something a user can run, and nothing comes before what it depends on. M20 to M22 have full tickets; M23 to M31 have a spec and ticket titles, written in full when they come up (D69).

| Milestone | A user can then | Decisions | Tickets | State |
|---|---|---|---|---|
| **M20 Base foundations** | parse real-world Postgres (95% of a frozen corpus) into a complete owned AST through typed dialect hooks, with `--dialect ansi` | D2, D21, D38, D42, D43, D57 (mapped spans), D72, D73, D74, D90, D91 | `.scratch/chronicle-m20-base/` | in progress: `ansi` renamed (01), statement hooks with SQLite `PRAGMA` (02), the dialect layer groomed (09, D90), the lexer knows only the common lexical set (22, D91) and lexes declared token shapes (23), a token carries the shape it matched (24), Unicode escapes are a declared content kind (25), and a string prefix that pairs them with backslash escapes fails the dialect's build (26); the dialect layer is split (10): language data in `chronicle-language`, `Syntax` and the hook API in the parser, `Dialect` in authoring with no default base; the hook API is hardened (16): a hook ends at the end of input or when it loops without consuming, nests within the nesting limit, and gets no silent kinds, and only the grammar gives a word its kind; a chain of same-level operators is one flat node, so no long input overflows the stack (15); and the Postgres corpus runs with the Postgres dialect behind an accepted-list, with one Snowflake file (08); a hook can add syntax at each of the engine's places, and each core node kind has a shape contract (11); the owned AST has a place for every part of a query (06), and every clause no analysis reads is counted (13); a binary can bring its own dialects (04); the documents state measured coverage (14); the frozen Postgres corpus is chosen, with its starting rate recorded (18); ANSI's words are its own data, with `LIMIT` and `RETURNING` free as names (27); text is read through a source set, on disk or in memory, and an error in text produced from several files points into the original (05); every core statement has a node in the owned AST that says its effect (17); Postgres's statements with first words `ansi` lacks parse, with `VALUES` and `TABLE t` as queries (19); `NULL`, `TRUE`, `FALSE` and functions written without brackets are values in the tree and the AST, not columns (29); and Postgres and Snowflake state themselves (30) |
| **M21 Project description** | run `chronicle --env dev` against a `chronicle.toml` with environments, engines and folder rules | D46 to D50, D52 | `.scratch/chronicle-m21-project/` | planned |
| **M22 Binding a project** | see every unknown table, column, CTE and `*` input across a project and the projects it reads, with certainty and fixes, as `text` | D8, D9, D10, D28, D29, D34, D42, D51, D53, D63, D77, D79, D89 | `.scratch/chronicle-m22-binding/` | planned |
| **M23 Types and constraints** | see type mismatches, invalid literals and invalid `GROUP BY`s | D4 to D7, D24 | `.scratch/chronicle-m23-types/` | planned |
| **M24 Catalog** | query objects and their properties, lineage included; accept findings and keep a baseline | D11, D13, D16, D17, D25, D26, D30, D34, D53 | `.scratch/chronicle-m24-catalog/` | planned |
| **M25 Outputs** | get findings as `json`, `sarif`, `parquet` or `markdown` | D59, D60 | `.scratch/chronicle-m25-outputs/` | planned |
| **M26 `chronicle-lint`** | turn on habits, rerun-safety, data-safety, operational and deprecation rules | D8, D62 to D64, D66, D67, D82 | `.scratch/chronicle-m26-lint/` | planned |
| **M27 `chronicle-migrations`** | check a Flyway, golang-migrate or dbmate sequence with placeholders, and models against it | D54 to D57, D88 | `.scratch/chronicle-m27-migrations/` | planned |
| **M28 `chronicle-connect` and ingestion** | refresh declarations and statistics from a Postgres database, or offline | D31 to D33, D56, D65, D87 | `.scratch/chronicle-m28-connect/` | planned |
| **M29 `chronicle-inspect`** | compare environments or a build against a state file; see drift, renames, orphans and lineage | D36 to D41, D51 (published declarations), D66 | `.scratch/chronicle-m29-inspect/` | planned |
| **M30 Language server** | see findings, hover and go-to-definition in an editor, and switch environment | D9, D10, D49 | `.scratch/chronicle-m30-lsp/` | planned |
| **M31 Across engines** | check a project spanning engines, with a second full dialect | D12, D61 | `.scratch/chronicle-m31-engines/` | planned |

### M20 Base foundations

The `standard` dialect becomes `ansi`. The dialect layer is split by who reads what (D90): language data below the parser, the parser engine with its hook API, `Dialect` assembled in authoring, and ANSI a dialect built like any other. Typed hooks replace the `Rule` interpreter (D73), then Postgres lowering hooks are written on them. The owned AST gets a place for every clause, including `Wildcard` (D2, D42). The source-set interface (D38) and mapped spans (D72) arrive here because binding (M22), dynamic SQL and migrations (M27) build on them. Done when at least 95% of a frozen, real-world Postgres corpus parses with `--dialect postgres`, and every statement that parses lowers with no construct dropped, every unanalysed part counted as `NotChecked`.

### M21 Project description

`chronicle.toml` with environments, engines, stated resolution contexts, folder rules with header override, the layered context, built-in schemas declared by dialects, and one environment per run. Dialect default schemas are removed. Done when a project with two folder rules and two environments checks under each with `--env`, and an unstated level gives "state the search path". Needs M20's source set.

### M22 Binding a project

Names across files in any order, columns, CTEs, subqueries, `*` expansion, in-file session state, the operator tree, certainty states with typed reasons and propagation, the checks mechanism with correctness rules and fix blocking, schema changes outside migrations (D89), duplicate definitions (D34), upstream projects by path (D51), and `text` output. The binder stops reading the catalog. Done when a dbt `target/run/` project reports every unknown name with a fix and one root cause per cascade. Needs M20 and M21.

### M23 Types and constraints

The open type mechanism, casts, literal validation, SQL-defined types, constraints with trust, and meaning equality with the `GROUP BY` check. Needs M22.

### M24 Catalog

Property definitions, open object kinds, derived properties including lineage, views with their policies, every `SchemaChange` variant, conflicts and precedence, acceptances, assertions and the baseline with the ratchet. Needs M23.

### M25 Outputs

The remaining output formats and the stored-file formats. Needs M24 for what findings carry.

### M26 `chronicle-lint`

The rule families on top: habits and rerun safety (with guards moved from the ANSI grammar into dialects), data safety through lineage, operational rules from statement properties, deprecation, and dbt materialisation assertions. Needs M24.

### M27 `chronicle-migrations`

Tool kinds, ordering, placeholders, one logical source with mapped spans, and the tool's own rules. Applied-migrations checks wait for M28. Q1 below is decided before this milestone starts.

### M28 `chronicle-connect` and ingestion

Postgres first: retrieval queries generated from property definitions, the refresh command, generated declarations, the property cache, applied migrations, the offline route, schema dumps, and refusing anything but reads. Needs M24 and, for applied migrations, M27.

### M29 `chronicle-inspect`

Comparison, state files with build identity, pending and drift, renames, orphans and unused objects, lineage queries, and published upstream declarations. Needs M28 for observed sources.

### M30 Language server

Diagnostics, hover with explanations, go-to-definition and environment switching, built on the same checks and switches as the CLI. Needs M22; gains with every milestone after it.

### M31 Across engines

Federated catalogs, SQL inside strings, shared metastores, and a second full dialect. Needs M21 and M22.

## Open questions

Each needs a decision before its milestone builds it; until then nothing depends on it.

### Q1. Can a schema dump be a migration baseline? (before M27)

A dump is an observed source (D87). Many projects do not migrate from an empty database: Flyway's `baseline` marks a database as version N, teams squash old migrations into a dump, and Rails apps load `structure.sql`. The replay then needs a starting schema, and a dump is the obvious one, but a dump does not say which migrations it already contains, and applying one twice fails.

To investigate:

- Which tools record the applied version inside the dump: Rails `schema_migrations` does; Flyway's `flyway_schema_history`, Django, Alembic's `alembic_version` and golang-migrate's `schema_migrations` in a `pg_dump`?
- If the version is there, can the applied-migrations list (D56) be read from the dump, so no version needs declaring?
- Otherwise, how `chronicle.toml` declares a baseline and its version, and how that differs from declaring a dump as an observed source.
- What happens when a migration at or below the baseline version is edited later.
- Whether drift is then reported against the replay from the baseline.
- Whether this matters for engines without a dump format (BigQuery, Snowflake).

Done when each case (Flyway baseline, squashed history, Rails `structure.sql`) has an agreed behaviour or is rejected with a reason, recorded in decisions.md.

### Q2. The lexical reference for ANSI SQL

Resolved 18 December 2026 by D91: the SQL:2023 grammar, with the SQL:2011 working draft's rules where the 2023 rule text was not available. The research is in `.scratch/chronicle-m20-base/research-q2-sql-clause-5.md`. Snowflake readings still to verify against a live account are in `.scratch/chronicle-later/spec.md`.

### Q3. Crate names (before M22 and M30)

The checks mechanism and the language server have rows in the crate map but no crate names.

### Q4. The second dialect (before M31)

Which full dialect follows Postgres.

## Known gaps

Current behaviour that is wrong and not settled by a decision.

| Gap | Fixed in |
|---|---|
| The ANSI grammar accepts Postgres's `x::type` cast in every dialect. | M20-03 (it leaves `ansi`) |
| A `U&` escape that names a surrogate is an error in every dialect, but Postgres accepts a surrogate pair (`U&'\D83D\DE00'`) as one character, so that is a false error in Postgres. | not yet planned (needs a ruling: a declared choice) |
| Where a dialect declares `[` both as a name quote and as a symbol, the lexer decides by the character before it: a subscript after a name, digit, quote, `)` or `]`, a quote elsewhere. So `SELECT[Name]` reads a subscript, `1[x]` reads a subscript where it means a renamed column, and `arr [1]` reads a quote. No built-in dialect declares both (SQLite only quotes; Postgres and Snowflake only subscript). The fix needs the grammar to decide, because only it knows keyword from name (D91). | not yet planned (before a dialect declares both) |
| A size argument takes a large-object length (`10K`) for any type: `INTEGER(10K)` and `VARCHAR(10K)` parse (they did before M20-24, which narrowed only value positions). Every known type also takes two sizes (`VARCHAR(10, 2)`), because SQLite allows it, any number (`NUMERIC(1.5)`), and in SQLite a sign (`VARCHAR(-1)`). `DataType::logical` reports these for decimal and text types, but nothing the user runs calls it yet. Needs a per-type size rule. | M23 |
| `Display`, `Clone`, `==`, `Hash` and `Debug` of a logical type (`chronicle_types::DataType`) overflow the stack when it nests about 5,000 levels deep. Reading it from the tree and freeing it are safe, and no command calls the rest. | M23 (the type is rewritten) |
| The ANSI grammar accepts `IF [NOT] EXISTS` guards in every dialect; they are not ANSI SQL (Postgres calls them an extension; checked 14 December 2026). | M26 (each dialect declares its guard forms) |
| `ansi` accepts `LIMIT` and `RETURNING`, which are not ANSI SQL. | M20-03 |
| `snowflake` is not verified: no database or grammar has checked it, only its documentation. What the pages leave open is marked in `chronicle-dialects/tests/snowflake_rules.rs`, and most of it is rejected (`SET a = DEFAULT`, `COUNT(ALL a)`). | later (needs an account) |
| A test after `IS DISTINCT FROM` (`a IS DISTINCT FROM b IS NULL`) is accepted in Postgres, which rejects it: the parser asks for associativity of operators with two operands alone. | M20-32 |
| `sqlite` reads `TRUE` and `FALSE` as booleans always, but in SQLite a column of that name wins, so `SELECT true FROM t` can mean the column. | not yet planned (only binding knows the columns, M22) |
| `snowflake` accepts four forms its documentation does not have: `IS TRUE`, `IS FALSE` and `IS UNKNOWN`; an alias of the table an `UPDATE` or `DELETE` changes; `NULL` as a column constraint; and the type `CHARACTER VARYING` (ruled 24 December 2026). | later (needs an account) |
| In `snowflake`, two forms that parsed before M20-30 are errors when they are very long: `a LIKE ANY (..) ESCAPE '!'` where the brackets hold 256 tokens or more, and `POSITION(x IN y)` where `x` has 128 or more. The kind of a node is chosen before what it holds is read, and a hook looks ahead only so far. | not yet planned (needs a hook that can choose a node's kind late) |
| SQLite lacks, among others, `INSERT OR REPLACE`, `ON CONFLICT`, `WITHOUT ROWID`, `@name`/`$name` parameters, string aliases, `LIMIT a, b`, `INSERT INTO t AS x`, `ISNULL`/`NOTNULL`/`NOT NULL`, `==`, `a IN ()`, `a IN f(1)`, `FROM (t)`, `FROM ((SELECT ..))`, `OVER (w ..)`, `EXCLUDE`, `FILTER`, `VALUES` queries, `WITH` before `INSERT`, `RETURNING *` and aliases, `CAST(a AS)`, unknown types of several words, `ALTER COLUMN .. NOT NULL`, `DROP CONSTRAINT`, `CONSTRAINT k` on a column, `DEFAULT now`, `UPDATE .. SET (a, b) =`, `COLLATE`, bit operators, `INDEXED BY`, table functions, `EXPLAIN`, a bare alias `window` or `over`, `count(DISTINCT)`, `GLOB .. ESCAPE`, `a BETWEEN 1 = 1 AND 2`, `PRAGMA x = "a"`, `FROM t, t u ON 1`, `UPDATE .. FROM t u JOIN ..`, `INTEGER[3]`, a string as a name anywhere (`FROM 's'`), `REPLACE INTO`, `BEGIN` and `COMMIT`, `CREATE INDEX`, `UPDATE` and `DELETE` with `LIMIT`. | later |
| Forms of `FETCH` and `OFFSET` not supported yet. Postgres: `OFFSET 5` without `ROW`, `FETCH ..` before `OFFSET ..`, a function call or a name as the count without brackets, `LIMIT 5 OFFSET 5 ROWS`, `OFFSET 5 ROWS LIMIT 5`, `FETCH FIRST NULL ROWS ONLY`. Snowflake: `''` and `$$$$` as the count. | later |

## Later

Unscheduled work is in `.scratch/chronicle-later/`: more dialects (BigQuery, DuckDB, a full Snowflake), `--custom FILE.rs`, a dbt adapter mapping errors back to Jinja and reading materialisation, dynamic SQL, procedural function bodies, `CHECK` against literal `INSERT` data, near-duplicate detection, Liquibase and Alembic, `chronicle-security` once security needs its own data model, and Arrow IPC output.

## Not on the roadmap

A logical planner or optimiser. Chronicle says what is true; an optimiser decides what is better (D14). Every milestone keeps the constraints in [design.md, building a planner on Chronicle](design.md#building-a-planner-on-chronicle-d14), so a third party can write one on top.
