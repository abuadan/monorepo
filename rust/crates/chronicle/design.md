# Chronicle design

Updated 5 December 2026; aligned with the 13 December 2026 grooming decisions (decisions.md, D1 to D24). What Chronicle is for is in [README.md](README.md); the order of work is in [roadmap.md](roadmap.md). This file explains how the layers fit and why, proposes the dialect model, and answers the design questions raised in review.

## Contents

- [Layers](#layers), with diagrams [from a SQL file to results](#from-a-sql-file-to-results) and [crate dependencies](#crate-dependencies)
- Glossary: moved to [GLOSSARY.md](GLOSSARY.md)
- [What we take from sqlparser-rs and dbt Fusion](#what-we-take-from-sqlparser-rs-and-dbt-fusion)
- [Dialect model](#dialect-model) (hybrid, decided)
- [Building a planner on Chronicle](#building-a-planner-on-chronicle)
- [Identity in the semantic model](#identity-in-the-semantic-model) (decided)
- [Operator precedence](#operator-precedence)
- [Design questions](#design-questions) (includes the [type audit](#type-audit))

## Layers

```text
                                    core (D22)                                              │ crates on top (public API only)
source ─► lexer ─► parser ─► CST ─► lowering ─► owned AST ─► binder + types ─► semantic model ─┼─► lineage
                              │       (dialect hooks)                ▲                │         ├─► relational IR ─► optimisers, comparisons, duplicates
                              └► format, editor                      │                │         ├─► habits and safety rules (through the checks mechanism)
                                                                  catalog             │         ├─► statistics, derived properties, security
                                                     (sources: project, migrations,    └► correctness checks, go-to-def
                                                      snapshot, connectors)                     └─► CLI, LSP
```

| Layer | Holds | Used for | Why it is separate |
|---|---|---|---|
| CST (`chronicle-syntax`, `chronicle-parser`) | every byte, comments, exact spans; a homogeneous tree of kinds | formatting, lint autofix, editor positions, error recovery | layout must survive; it must exist for broken input |
| Typed CST views (`chronicle-views`) | read-only typed accessors over the CST | lints and editor features that need both meaning and position | cheap; no copy |
| Owned AST (M7) | Rust enums per construct with spans beside them; equality ignores spans | everything that reasons about meaning | needs equality, hashing, visitors and rewrites, which a CST cannot offer |
| Semantic model (M7, M8) | definitions and references as an arena with typed ids; a type for every expression; output schema of every query, with entries for synthesised columns (set operations, `USING`, write feeds; D20); column derivation: which columns feed each output column and which only filter or join (D21) | compile-time correctness, go-to-definition, hover | relationships form a graph; the tree stays a tree |
| Relational IR (M10, on top) | what each statement does to data: scan, filter, project, join, aggregate, window, set operations, sort, limit, values, write, extension (D18 to D20) | optimisers, comparisons between states, duplicate detection | consumers written once work on every dialect, including ones written after them |
| Catalog (`chronicle-catalog`, M7, M11, M15) | open object kinds (D11): relations, columns, types, constraints with trust, functions, sequences, indexes, descriptions; every fact with certainty and provenance per environment (D10); `SchemaChange` history; sources compared side by side and conflicts between them. No statistics (D16), no access information (D15) | binding, typing, correctness checks | schema facts outlive a query and come from many sources; checking, lineage and migrations all use it and none owns it |
| Lineage (`chronicle-lineage`, M10, on top) | column-level lineage graph from the semantic model's column derivation (D21); broken edges from `SchemaChange` history | CLI, LSP lineage view | one graph type for every consumer |
| Migrations (`chronicle-migrate`, M9) | nothing kept: validates migrations in version order against a temporary state and outputs `SchemaChange` values | checking migrations; feeding the catalog and lineage | migrations are ordered, models are not; keeping them apart keeps model checking order-free |
| Checks mechanism (core, M7-10) | rule trait, levels, settings, findings, evidence, fixes, counts (D8) | correctness rules in the core; every rule crate | one way to report and switch every rule |
| Rule crates (`chronicle-lint`, M13, on top) | habits rules (rerun safety, partition filters, naming) and later safety rules | CLI, LSP | rules beyond correctness are opinions; they plug into the core mechanism (D22) |
| CLI (`chronicle-cli`) | the `chronicle` binary and `chronicle_cli::run(registry)` | the one entry point: parsing, checking, catalog, lineage, migrations, linting | it depends on every crate, so nothing may depend on it |

**Chronicle does not implement a logical planner or optimiser.** Chronicle says what is true; an optimiser decides what is better (D14). The relational IR is a logical algebra without rewrite rules, optimisation, cost or physical choices. The IR and the semantic model are complete and public, so a third-party planner may start from them. See [Building a planner on Chronicle](#building-a-planner-on-chronicle).

Two rules hold across layers: **unknown is not wrong** for correctness (missing schema facts or types make a fact `Unknown` with a reason, never an error; safety rules may treat unknown as risky, D10) and **every result points back to source** (a span on every value, so any diagnostic or lineage edge can be shown in the editor).

### From a SQL file to results

Each stage, what it produces and what that represents, and the crate that holds it. Stages marked *planned* do not exist yet.

```mermaid
flowchart TD
    file[".sql file<br/><i>chronicle-source</i>"]
    lex["Lexing<br/><i>chronicle-lexer</i>"]
    parse["Parsing<br/><i>chronicle-parser</i><br/>rules from <i>chronicle-dialect</i>"]
    cst["CST<br/><i>chronicle-syntax</i>, views in <i>chronicle-views</i>"]
    lower["Lowering<br/><i>chronicle-ast</i><br/>dialect hooks, planned M7-15"]
    ast["Owned AST<br/><i>chronicle-ast</i>"]
    catalog["Catalog: schema facts<br/><i>chronicle-catalog</i>"]
    bind["Binding and typing<br/><i>chronicle-binder</i><br/>types planned M8"]
    model["Semantic model<br/><i>chronicle-binder</i>"]
    checks["Correctness checks<br/>checks mechanism, planned M7-10"]

    file --> lex --> parse --> cst --> lower --> ast
    ast -- "DDL becomes SchemaChange" --> catalog
    ast --> bind
    catalog --> bind
    bind --> model --> checks

    subgraph top ["Crates on top: public API only (D22)"]
        lineage["Lineage<br/><i>chronicle-lineage</i>, planned M10"]
        ir["Relational IR<br/>planned M10-01"]
        rules["Habits and safety rules<br/><i>chronicle-lint</i>, planned M13"]
        front["Front ends<br/><i>chronicle-cli</i>; LSP planned M14"]
    end

    model --> lineage
    model --> ir
    model --> rules
    cst --> rules
    checks --> front
    lineage --> front
    rules --> front
```

| Stage | Turns | Into | It answers | Crate |
|---|---|---|---|---|
| Source | a file on disk | text with a `FileId`, byte spans, line index | where is this byte? | `chronicle-source` |
| Lexing | text | tokens | where does each token end, and what kind is it? | `chronicle-lexer` |
| Parsing | tokens | CST (lossless tree), parse errors | what was written, every byte and comment? | `chronicle-parser`, with the dialect's rules from `chronicle-dialect` and node kinds from `chronicle-syntax` |
| Views | CST | typed read-only accessors | the same, with typed access for editors and lints | `chronicle-views` |
| Lowering | CST | owned AST | what was written, in a form with equality and visitors | `chronicle-ast`; dialect hooks (M7-15) |
| Catalog | AST definitions, and later snapshots, migrations and connectors | schema facts and `SchemaChange` history | which objects exist and what shape they have? | `chronicle-catalog` |
| Binding and typing | AST and catalog | semantic model | what does each name and expression mean? | `chronicle-binder` (types M8) |
| Correctness checks | semantic model | findings | is the SQL correct? | checks mechanism (M7-10) |
| Lineage *(on top)* | semantic model | lineage graph | which columns feed which? | `chronicle-lineage` (M10) |
| Relational IR *(on top)* | semantic model | IR | what does each statement do to data? | planned (M10-01) |
| Rules *(on top)* | CST, AST, semantic model | findings | habits and safety | `chronicle-lint` (M13) |
| Front ends *(on top)* | all of the above | terminal output, editor features | | `chronicle-cli`; LSP (M14) |

### Crate dependencies

An arrow means "depends on". Solid boxes exist today (from each crate's `Cargo.toml`, 14 December 2026); dashed boxes are planned. Dependencies run one way: the core never depends on a crate on top, crates on top use only public API (D22), and nothing depends on `chronicle-cli`.

```mermaid
flowchart BT
    lexer[chronicle-lexer]
    syntax[chronicle-syntax]
    types[chronicle-types]
    source[chronicle-source] --> lexer
    diagnostics[chronicle-diagnostics] --> lexer
    dialect[chronicle-dialect] --> lexer & syntax & types
    parser[chronicle-parser] --> dialect & lexer & syntax & diagnostics
    views[chronicle-views] --> dialect & syntax & types
    ast[chronicle-ast] --> parser & views & source & syntax & lexer
    catalog[chronicle-catalog] --> ast & dialect & source
    binder[chronicle-binder] --> ast & catalog & dialect & diagnostics & source
    authoring[chronicle-authoring] --> parser & views & lexer & source & syntax & diagnostics
    dialects[chronicle-dialects] --> authoring
    facade[chronicle] --> authoring & ast & catalog & binder & dialects
    cli[chronicle-cli] --> facade & ast & binder & catalog & dialects & diagnostics
    testing[chronicle-dialect-testing] --> parser & diagnostics
    benchmark[chronicle-benchmark] --> facade & dialects

    lineage[chronicle-lineage]:::planned -.-> binder
    lint[chronicle-lint]:::planned -.-> binder
    migrate[chronicle-migrate]:::planned -.-> catalog
    cli -.-> lineage & lint & migrate

    classDef planned stroke-dasharray: 5 5
```

`chronicle` is a library facade only: it re-exports the authoring API with the AST, catalog, binder and built-in dialects. Built-in dialects depend on `chronicle-authoring`, not on `chronicle`, so the facade can sit above them. The relational IR, statistics, security and derived-properties crates (D16, D18, D20, D15) have no crate names yet and will also sit above `chronicle-binder`.

## Glossary

Moved to [GLOSSARY.md](GLOSSARY.md).

## What we take from sqlparser-rs and dbt Fusion

**sqlparser-rs** (Apache DataFusion's SQL parser): one owned AST (`Statement`, `Expr`, ... enums) with `Visit`/`VisitMut` for rewrites, `Display` that prints SQL back, spans on nodes (since 0.53), and a `Dialect` trait of `supports_*` flags plus hooks (`parse_statement`, `parse_prefix`, `parse_infix`) where a dialect can take over parsing.

| Take | Leave |
|---|---|
| owned AST with equality, visitors and printing back to SQL (M7) | lossy parsing: no comments or whitespace, so no formatter or exact autofix |
| dialect grammar differences as Rust hooks, not an interpreted rule language (M6) | the AST as the union of every dialect, and `if dialect.supports_x()` scattered through the parser |
| `supports_*` style switches for small differences, as validated data | stopping at the AST: no binder or types |

**DataFusion** (the planner usually paired with sqlparser-rs): a `ContextProvider`-style catalog interface, which M7's `Catalog` trait follows. DataFusion is also the model for what a **third-party** planner on Chronicle would look like (it plans from sqlparser-rs's AST plus a catalog); Chronicle does not copy its planner.

**dbt Fusion** (dbt's Rust engine, built from SDF): parses each warehouse dialect with a full grammar plus **data type and function definitions per dialect**, uses DataFusion's logical plan internally, derives **column-level lineage at compile time**, analyses a whole project statically without querying the warehouse, and ships one binary with an integrated **language server**. Take: function and type catalogs per dialect (M8), compile-time column lineage (M10), whole-project static analysis (M7), one binary for CLI and LSP (M14). Leave: generated ANTLR grammars per warehouse (heavy, not lossless, hard for a third party to extend) and a full logical planner (Chronicle gets lineage from its semantic model instead, D21).

## Dialect model

**Status: hybrid approach decided (5 December 2026). Not started.** The points at the end are all settled.

### Requirements

1. A person building a **new SQL dialect** can define it on Chronicle without forking it: words and lexing, extra syntax, what the syntax means, and the types and functions it has. Planning is out of scope, but a dialect author can build a planner on the result.
2. Easy: a small dialect is tens of lines; nothing is linked by strings; mistakes are compile errors where possible and build-time errors otherwise.
3. One model for built-in dialects and third-party ones (built-ins use only the public API).
4. Chronicle works as a library (register dialects in code) and as an application (the CLI ships the built-in dialects; a custom binary can add more).

### What changes from today

Today a dialect is **data interpreted by the parser**: lexical options, words and the operator table (good), but also clauses, statements and expression forms written as nested `spec::seq([...])` rule values, with Rust extensions linked by name strings. The interpreter is large (`spec.rs`, `dialect.rs`, `syntax.rs`, `grammar/engine.rs`, about 150 KB), and the main reason for data, loading dialects from files, has been dropped.

### Proposal: a dialect is data for tables, typed hooks for behaviour

```rust
pub struct Dialect {
    tables: DialectTables,            // data: lexing, words, operators, set operators, types, clause order
    syntax: Vec<Arc<dyn SyntaxHook>>, // grammar additions (M6)
    lower: Vec<Arc<dyn LowerHook>>,   // private CST nodes → owned AST (M7)
    builtins: Vec<CatalogEntry>,      // built-in functions, operators, types: catalog entries with built-in provenance (D11, M8)
}

let flux = Dialect::builder("flux")
    .extends(Dialect::standard())
    .lexical(|l| l.parameters(ParameterStyles::COLON_NAME))
    .reserve([kw!("PRAGMA")])
    .operator(StandardLevel::Additive, Operator::infix(Symbol::Arrow))
    .statement(PragmaStatement)        // impl SyntaxHook: typed, no name string
    .lower(PragmaStatement)            // the same type lowers its own node
    .function(fn_sig!("json_extract(json, string) -> json")) // a built-in catalog entry
    .build()?;
```

| Part | Form | Why |
|---|---|---|
| lexical options, words, operator levels, set operators, data types, clause order | data on the builder (as today) | they are tables; validated once; already work |
| statements, clauses at a slot, prefix and infix forms, table factors | `SyntaxHook` trait: `fn first_words(&self) -> &[Word]` for dispatch and `fn parse(&self, p: &mut ParserApi) -> Result<NodeKind, ParseError>` | code is easier to write and debug than a rule language; this is sqlparser-rs's model, but it emits lossless CST events |
| private node kinds | `p.node::<PragmaStatement>()`: the kind is allocated for the hook's type | no name strings |
| meaning of new syntax | `LowerHook`: to existing AST variants (desugar) or an `Extension` variant | the semantic layers see roles and core variants only |
| built-in functions and operators | signatures as data on the builder, loaded as catalog entries with *built in* provenance; no separate registry (decisions.md D11) | needed for typing; per dialect, as in dbt Fusion; one lookup path for built-in and user-defined functions |

The engine keeps the guarantees it gives today, for hooks too: a hook that accepted its first words must consume at least one token, events must balance, errors carry exact spans, clause order and duplicates are checked by the slot engine, and recovery synchronises on every hook's first words.

### Where dialects live: one file per dialect

Built-in dialects live in a new crate, `chronicle-dialects`, one file each:

```text
chronicle-dialects/src/
  lib.rs          registry of the built-ins: name → fn() -> Dialect
  standard.rs
  bigquery.rs
  duckdb.rs
  postgres.rs
  snowflake.rs    (replaces the Snowflake POC)
  sqlite.rs       (moved from chronicle-sqlite; the example to copy)
```

Every dialect file has the same shape and uses only Chronicle's public dialect-writing API. Built-ins import it from `chronicle-authoring`, since `chronicle` depends on `chronicle-dialects` and a built-in importing `chronicle` would be a cycle; a user's file imports the same items through `chronicle`'s re-export (decisions.md, 12 December 2026):

```rust
// bigquery.rs (built-ins import chronicle_authoring; a user's own acme.rs imports the same API as chronicle::dialect)
use chronicle_authoring::{Dialect, Fold, ParameterStyles /* ... */};

pub fn dialect() -> Dialect {
    Dialect::builder("bigquery").extends(Dialect::standard()) /* ... */ .build()
}
```

That rule is the point: a built-in dialect and a user's dialect are the same kind of file, so the built-ins are the worked examples and nothing a built-in does is closed to a user. `chronicle-dialects` depends on `chronicle-authoring` (the dialect-writing API), not the reverse, so the parser never knows about any particular dialect; `chronicle` is the top crate and re-exports the authoring API with the AST, catalog, binder and dialects.

### Using your own dialect without waiting for a release

Rust is compiled, so "point Chronicle at a `.rs` file" needs a build step. The options:

| Option | How | Cost |
|---|---|---|
| A. Build on demand (later) | `chronicle --custom ./acme.rs --project models/` generates a small cached cargo project (Chronicle at the CLI's exact version + the user's file + a `main` that registers `acme::dialect()`), builds it once, and runs it. Later runs reuse the cached binary until the file changes. | needs a Rust toolchain on the machine; Chronicle's crates either published or from a local checkout given by path; network access or a warm cargo cache the first time; a full first compile. If any is missing, `--custom` says which and points at option B |
| **B. Custom binary (first)** | the user writes a three-line `main` calling `chronicle_cli::run(Registry::builtin().with(acme::dialect()))` | they manage the build; no magic |
| C. Library | the user's program depends on `chronicle` and passes the dialect directly | for tools, not for the CLI |
| D. Dynamic loading (`.so`/`.dll`) or a WebAssembly plugin | load compiled dialects at run time | Rust has no stable ABI, so a `.so` must be built with the same compiler and Chronicle version; WebAssembly needs a runtime dependency and makes every parser hook cross a sandbox boundary. Not recommended now |

Order (decided 5 December 2026): B and C in M6; A (`--custom FILE.rs`) after several built-in dialects exist and the authoring workflow has been used, since A only writes B for you. No PR or release is needed for any of them; a dialect can be upstreamed later by copying the file into `chronicle-dialects`.

### Settled and open points

1. **Decided:** hooks replace the `Rule` interpreter entirely; one mechanism. Accepted loss: rules are data, so a tool could read them to list every keyword that may come next (editor completion); a hook is code, so only its declared first words are visible.
2. **Decided:** "dialect" is the one name (no separate "flavour"); its tabular data part is `DialectTables`.
3. **Decided:** build-on-demand (option A) comes after options B and C, once dialects and the workflow are proven.
4. **Decided:** the convention is one `.rs` file per dialect, and that should be enough. A user who wants more (several files, a dependency such as `regex`, tests, publishing) may make a crate: it builds its own binary through `chronicle_cli::run` (option B), and `--custom` accepts that binary as well as a `.rs` file (`chronicle --custom ./acme/target/release/acme --project ..` runs it with the same arguments). Chronicle never builds a user's crate itself.

## Building a planner on Chronicle

**Decided 5 December 2026:** Chronicle does not implement a logical planner or optimiser, and does not need one for its aims (understand, bind and type SQL, check its correctness, and expose the results as public building blocks, D22; lineage and statistics are crates on top, D16, D21). A logical planner is a **future goal for others**: someone building a new SQL dialect or engine should be able to write their planner using Chronicle as the base. The architecture must keep that door open.

What a planner author would do: take Chronicle's semantic model for a query (every name resolved, every expression typed, every query's output schema known), and the relational IR if it helps, and turn them into their own plan nodes, the way DataFusion plans from sqlparser-rs's AST plus a catalog.

**Constraints on Chronicle's design so that is possible** (each layer is checked against these):

1. **Nothing meaningful is lost in lowering.** The owned AST keeps everything that changes a result: join type and condition, set quantifier (`ALL`/`DISTINCT`), null ordering, window frames, `LIMIT`/`OFFSET`, `DISTINCT ON`, collation, casts written by the user. A planner must never have to go back to the CST.
2. **The semantic model is complete, not only diagnostics.** Binding produces ids for every definition and reference, a type for every expression (D4), the output schema of every query and subquery, the scope each name came from, and implicit casts the type checker inserted. It is a public data structure, not internal state of a checker.
3. **Function and operator identity is resolved.** Each call and operator in the model points at a signature in the catalog, where dialect built-ins are entries with *built in* provenance and carry volatility and null behaviour (D11) (`json_extract(json, string) -> json`), so a planner maps it to an implementation without parsing names again.
4. **Dialect constructs are reachable.** A dialect's own syntax lowers to core building blocks (including common non-ANSI ones) or to one of three `Extension` kinds whose binding needs the dialect declares (D21, D23), so the dialect's planner can handle it; core code passes it through untouched.
5. **Public and complete; stability comes at the first release** (Chronicle is pre-alpha, 13 December 2026). The owned AST, semantic model, relational IR and catalog trait are public; equality and hashing ignore spans; visitors exist for every type.
6. **A read-only relational IR, public and complete enough to plan from.** The IR (D18 to D20) is a layer on top of the semantic model. It has no rewrite rules, optimiser, cost or physical choices. A planner may start from it or ignore it; Chronicle never requires a planner to use it.
7. **No planner in Chronicle.** No rewrite rules, cost model or planner hook in any Chronicle crate; the IR is a logical algebra, and choosing between plans belongs to a downstream crate (D14).

**Done when (checked at M10, ticket M10-06):** a test-only crate outside Chronicle turns the relational IR and semantic model of `SELECT a + b FROM t WHERE c > 1` into a toy plan (`Project(Filter(Scan))`) using only public API and without reading the CST; and a consumer written against the IR works unchanged on a test dialect it has never seen (D18).

## Identity in the semantic model

**Decided 12 December 2026** (scoping for M7-01). The binder records what every reference resolved to. Columns and CTEs (M7-03, M7-04), types (M8), lineage (M10), go-to-definition (M14) and the planner door all read that record. Lineage, **CTE steps included**, is persisted in the manifest (M10-04/05) and **compared between commits**, so identities must survive edits that do not touch them. *Under review 13 December 2026: whether lineage is stored and compared, or both sides are rebuilt from their sources, is Q6b.*

**Two identities.**

- **Inside one run:** typed ids (`RelationId`, later `ColumnId`, `LocalId`) index the model's arena, so a lookup compares numbers rather than names. Ids never leave the run that made them: not into the manifest, not across editor edits. They are only obtained from the model that owns them.
- **Across runs:** every definition stores an `ObjectKey`. The model converts both ways: `key(id)` (a `Result<&ObjectKey, ForeignId>`: ids carry their model's brand, so an id from another model is a `ForeignId` error, never another relation's key), and `lookup(key)`, which returns `Found`, `Ambiguous` or `NotFound`. `Ambiguous` is for a key held by more than one definition (the same table defined twice, a duplicate CTE, drift between sources). It is a result, never a panic.

**`ObjectKey` is canonical.** Unquoted names are folded with the dialect's `Fold` and quoted names are kept exact (`"Orders"` and `orders` differ in Postgres). A temporary table's key includes its file.

**Relation names have three levels**, catalog, schema and table (SQL's terms; a database in Postgres and Snowflake, a project and dataset in BigQuery). A name fills levels from the right (`t`, `s.t`, `c.s.t`). A level left out is the dialect's static default where it has one (the Postgres schema `public`, then the file's `search_path` from M7-07; SQLite `main`), and otherwise `Qualifier::SessionDefault`, because the session decides it (the current database, BigQuery's job project and default dataset) and Chronicle does not know it. *This is how M7-01 works; it is superseded by the decision that the environment is always stated (decisions.md, 12 December 2026), whose design is grooming item 3.*

- The same written qualification gives the same key, so a fully qualified BigQuery or dbt name (`analytics.events.page_views`) resolves exactly.
- A reference whose key matches a definition except where one side has `SessionDefault` and the other a named level (`events.page_views` defined, `analytics.events.page_views` read) cannot be decided. It is `Unknown(SessionCatalog)` or `Unknown(SessionSchema)`: not verified, never an error. A later option naming the session's catalog and schema turns these into real checks.
- More parts than the dialect allows (four in Postgres) is the bind error `TooManyNameParts`.

```rust
enum Qualifier { Named(Name), SessionDefault }
enum ObjectKey {
    Relation { catalog: Qualifier, schema: Qualifier, name: Name },   // tables and views (M7-01)
    Column { of: Box<ObjectKey>, name: ColumnName },    // of a relation or a local step (M7-03)
    Local { owner: Owner, path: Vec<Segment> },         // CTEs and subqueries (M7-04)
}
enum Owner { Relation(/* schema, name */), File { path: ProjectPath, query: u32 } }
enum Segment { Cte(Name), Subquery(Name), UnnamedSubquery(u32) }
enum ColumnName { Named(Name), Position(u32) }
```

A CTE is keyed by the object that contains it, so view `revenue`'s CTE `paid_orders` is `revenue / paid_orders`, and a nested `WITH` adds path segments. A bare `SELECT` file (dbt's `target/compiled/`) defines no object, so its owner is the file plus the query's position in it. The exact field types are left to the tickets that build each variant.

**Unnamed parts: position in the key, fingerprint beside it.** Three parts have no name: a subquery without an alias, an output column without a name (`SELECT a + b`) and a query's position in a bare file. Their keys use positions, which shift when something is inserted before them. Each also stores a **fingerprint**: a hash of its owned AST that ignores spans (the AST's equality already does), is deterministic and is versioned. The fingerprint is not part of the key. *Amended 13 December 2026 (D24): the core keeps the positional key; fingerprints are built on top from public visitors and `ObjectKey`s, and whether lineage is stored and compared between commits or rebuilt from sources is Q6b.*

**Comparing two commits** matches nodes by key first, then matches whatever is left on either side by fingerprint, and reports those pairs as "matched by content". A moved or renamed bare file is found the same way. An edit inside an unnamed subquery is reported as a change, because its key still matches. *Under review 13 December 2026: comparing states is Q6b, and fingerprints are built on top (D24), so this matching belongs to a crate on top.*

Rejected:

- **Names used everywhere,** with no ids. Every lookup inside a run would compare names.
- **The fingerprint as the key.** Any edit to an unnamed expression would turn into a removal plus an addition, hiding the change a comparison exists to show.
- **Position only.** Inserting a subquery would reshuffle every unnamed node after it, and comparisons would be noisy.

A lint (M13-04) suggests naming unnamed subqueries and columns, so a project can move to purely name-based keys.

**Relational IR (M10-01).** The IR stays the same for a single-use CTE and the same subquery (D19); `USING` keeps its merged column, so it is not the same as `ON`. Each part of it records which step produced it (a CTE name, a subquery alias or a position), and that record is ignored by equality, as spans are. Lineage does not read the IR: it takes the steps from the semantic model's CTE and subquery definitions (D21).

**Not decided here:**

- caching between editor edits (M14-01),
- the manifest's tables and keys (M10-04),
- the fingerprint's hash function: no longer a core decision (D24); whoever builds fingerprints on top chooses it, and it must not change between Rust releases.

## Operator precedence

The ANSI operator table (the `standard` dialect's), loosest first, as declared by `standard_levels()` in `chronicle-dialect/src/operators.rs`. The Pratt parser reads binding powers from the dialect; no operator is written in the parser. A dialect adds a level relative to another (`TighterThan(additive)`), never by number.

| Level | Assoc | Operators |
|---|---|---|
| `or` | left | `OR` |
| `and` | left | `AND` |
| `not` | right | prefix `NOT` |
| `is` | left | postfix `IS [NOT] NULL`, `IS [NOT] TRUE/FALSE/UNKNOWN`; infix `IS [NOT] DISTINCT FROM` |
| `comparison` | none | `=` `<>` `!=` `<` `<=` `>` `>=` |
| `predicate` | none | `[NOT] IN`, `[NOT] SIMILAR TO`, `[NOT] LIKE [ESCAPE ..]`, `[NOT] BETWEEN .. AND ..` |
| `additive` | left | `+` `-` `\|\|` |
| `multiplicative` | left | `*` `/` `%` |
| `unary` | right | prefix `+` `-` |
| `cast` | left | infix `::` (right side is a type) |

Why: `NOT a = b` is `NOT (a = b)`; `a = b IS NULL` is `(a = b) IS NULL`; `a + 1 IN (2)` is `(a + 1) IN (2)`; `a < b < c` is an error (`NonAssociativeOperator`). For set operators, `INTERSECT` binds tighter than `UNION` and `EXCEPT`, all left-associative. Lexical precedence: comments before `-` and `/`; longest operator first; exponents before `+`/`-`.

## Design questions

Answers to the review notes of 5 December 2026, from reading the code at `26b178e`. Running example: `SELECT t.a + b FROM t` parses to

```text
Root
  Query
    Select
      Keyword "SELECT"
      Whitespace " "
      SelectList
        SelectItem
          BinaryExpression
            ColumnRef > Path > NameRef > Identifier "t"
                             Dot "."
                             NameRef > Identifier "a"
            Whitespace " "
            Operator "+"
            Whitespace " "
            ColumnRef > Path > NameRef > Identifier "b"
      Whitespace " "
      FromClause
        Keyword "FROM"
        Whitespace " "
        TableReference > Path > NameRef > Identifier "t"
```

### Lexing

**Why is there no separation between the lexer and the tokenizer?** *Answered (M5-04, 12 December 2026).* There is, and it is now one pipeline with three stages and one diagram in [LEXING.md](../chronicle-lexer/LEXING.md#the-pipeline):

| Stage | Where | Answers | Public? |
|---|---|---|---|
| `Scanner` | `chronicle-lexer/src/scanner.rs` | where does the next token end? | private to `chronicle-lexer` |
| `Lexer` | `chronicle-lexer/src/lib.rs` | what kind of token is that slice? (`Number`, `Word`, `String`) | public |
| `Input` | `chronicle-parser/src/input.rs` | what does this dialect make of it? (keyword or identifier; glued `@stage` forms; `SyntaxKind`) | crate-private |

The scanner/lexer split came from the `1eg3` and `$ign` bugs, where *where a token ends* and *what it is* were tangled. `Scanner`, `RawToken` and `RawKind` are now crate-private (no consumer outside the lexer's own tests used them), so `Lexer` is the one way in. `TokenClassification` was deleted: it held the same two facts as `Token::kind()` and `Token::error()`.

**What is the relationship between core kinds, keywords and roles; why does the SQLite example redefine syntax kinds?** Three vocabularies:

| Vocabulary | Type | Names |
|---|---|---|
| Keywords | `Keyword` enum (376, generated from `data/keywords.txt`) | **words** (`SELECT`, `DATE`) |
| Syntax kinds | `SyntaxKind` (`u16`; 88 core kinds, dialect kinds from `SyntaxKind::CORE_END`) | **tree shapes** (`Select`, `BinaryExpression`, token kinds) |
| Roles | `Role` enum (~30) | **constructs with known meaning** (`Where`, `Join`); each maps to one core kind |

They meet in one place: a keyword in the tree is a `SyntaxKind::Keyword` token with its text; which `Keyword` it was is not stored. SQLite does not redefine `SyntaxKind`: `NodeRef::Private(node_name!("Pragma"))` asks the builder to allocate a new kind number named `Pragma`. It reads like a redefinition because the link is a string. The dialect model proposal replaces the string with a typed hook.

**How is a core kind's number decided?** By its position in the `core_kinds!` list in `chronicle-syntax`; no number is typed by hand, so adding a core kind is one line. The boundary `SyntaxKind::CORE_END` is the length of that list and the only definition (`chronicle-dialect` allocates private kinds from it; `PRIVATE_KIND_BASE` and the arbitrary `1024` are gone). Numbers can shift when the list changes because no tree is serialised.

### Type audit

M5-04, 12 December 2026, at `04c36a5` plus the M5-04 changes. Every type on the two paths, with the reason it exists. "Kept (M6)" means the decision is deferred because the type is part of the string-linked dialect hooks that M6 replaces.

**Source → token → event → tree → view**

| Type | Crate | Why it exists |
|---|---|---|
| `SourceText`, `SourceTooLarge` | lexer | prove once that the source fits Rowan's `u32` offsets, so no span can overflow |
| `Scanner` (private), `RawToken`, `RawKind` (crate-private) | lexer | an extent without a category: where a token ends |
| `Token`, `TokenKind`, `LexError`, `LexErrorKind` | lexer | the category of an exact slice plus any lexical error; a malformed token keeps its category |
| ~~`TokenClassification`~~ | lexer | **deleted**: the same pair as `Token::kind()` and `Token::error()`; `Token` holds them directly |
| `LexicalConfig`, `IdentifierQuote`, `StringPrefix`, `ParameterStyles` | lexer | the token shapes a dialect chooses; re-exported by `chronicle-dialect` and `chronicle-authoring`, not redefined |
| `Input` | parser (crate-private) | tokens after dialect interpretation; hides trivia from the grammar |
| `Event` | parser (crate-private) | lets the grammar speak only of significant tokens while one sink places trivia |
| `SyntaxKind`, `Sql`, `SyntaxNode`/`SyntaxToken`/`SyntaxElement` | syntax | the node and token vocabulary, and the Rowan language marker and aliases for it |
| `Parse` | parser | green tree, errors and dialect together; `Send + Sync` |
| `ParseError`, `ParseErrorKind`, `Expectation`, `FoundToken`, `Delimiter`, `Help`, `RelatedKind`, `ParseErrors`, `EmptyErrorList` | parser | the parse error model that converts to one `Diagnostic` |
| `AstNode` and the view structs and enums | ast | typed, lossless views over the CST for editors and lints; the owned AST (M7) is separate |

**Dialect builder → compiled config**

| Type | Why it exists |
|---|---|
| `DialectBuilder`, `SyntaxInput` | collect a dialect's differences before validation |
| `Dialect`, `DialectConfig`, `SyntaxConfig` | the compiled, validated, cheaply cloned result; the checks run once, in `build` |
| `ClauseSpec`, `SourceSpec`, `FormSpec` → `ClauseSlot`, `SourceSlot`, `FormSlot` | a declared rule, and the same rule with its references resolved and its position fixed; kept apart because one is user input and the other is checked data |
| `Level`, `Operator`, `OperatorTable`, `SetOperators` and their placement types | the operator table the Pratt parser reads |
| `Word`, `Symbol`, `Form`, `Part` (`operator_form`) | the spelling of keywords, operators and multi-token forms |
| `Name` and `NodeName` | **kept (M6).** Two types on purpose: `lower_snake_case` for clauses, sources and forms, `CamelCase` for node kinds, so one cannot be passed for the other; both are checked when made. They are the string links that M6-03 replaces with typed hooks, so merging them now would be redone |
| `Symbol` re-export (`chronicle-lexer` → `operator_form`) | **kept (M6).** `Symbol` is defined once, in the lexer, because the scanner reads the same list. `operator_form::Symbol` is the one public path every consumer uses (the parser, `chronicle-dialects` and `chronicle-authoring`); no crate imports it from the lexer except the dialect. The path belongs to the operator-form redesign |
| `LevelKey`, `ClauseKey`, `StandardLevel`, `CoreClause` | distinguish an ANSI item from a dialect's own, so a reference says which it is |
| `Role`, `NodeRef`, `NameSpec`, `NamePosition`, `Terminal`, `Rule`, `TypeSpec`, `TokenForm`, `ExtensionSlot` | the vocabulary a dialect uses to describe its grammar; replaced or reshaped by the hook model in M6 |
| `Keyword`, `KeywordClass`, `UnknownKeyword` | the generated reserved-word baseline |
| `Construct`, `DialectError`, `InvalidName`, `InvalidSymbol`, `InvalidStringPrefix` | typed validation errors for the builder and the constructors |

Two names are shared by different types, which is deliberate: `Operand` in `chronicle-views` is a view enum over expression operands and `Operand` in `chronicle-dialect::operators` describes the operand class an operator takes; `NamePosition` is one type (`spec::NamePosition`) re-exported by the parser.

### Parsing pipeline

**What is trivia?** Whitespace and comments (see the glossary). The sink's rule: trivia before a node belongs to the enclosing node, a node never ends in trivia, file-leading and trailing trivia belong to `Root`. That is why the space before `+` is a child of `BinaryExpression`.

**Why does `event.rs` exist instead of going straight to the tree?** Events let the grammar talk only about significant tokens while the sink inserts trivia by one rule (before this, 27 call sites inserted trivia by hand, with bugs). They also keep productions from building unbalanced trees and make the parse easy to test. They are not needed for wrapping (Rowan checkpoints do that) or for keeping Rowan out of the parser (it is a dependency anyway). Verdict: keep, and document why.

**Why do we need a tree sink?** We do not need the `TreeSink` *trait*: it had one implementation. M5-02 removed it (and `RowanSink`); `build_tree` is now a crate-private function that replays events into a `GreenNode`.

**The tree uses nodes but isn't really a tree.** It is a tree, but a homogeneous one: every node is a kind plus ordered children, not a typed struct. `BinaryExpression` has five children (two are whitespace), not `lhs`/`op`/`rhs` fields. That is what makes it lossless and dialect-extensible, and what makes it a poor model of meaning, which is why M7 adds the owned AST.

**`ColumnRef > Path > NameRef > Identifier` is a lot of steps.** Each says something the resolver needs: `ColumnRef` (this expression is a column, not a function or table), `Path` (dotted parts belong together), `NameRef` (a use, to be looked up) versus `Name` (a definition), token (spelling and quoting). rust-analyzer uses the same shape. It is right in a CST, where every part needs a span; in the owned AST `t.a` becomes one value, `ColumnRef { qualifier: [t], name: a }`.

**Data moves back and forth between similar structures. On purpose?** *Answered (M5-04, 12 December 2026); the list is the [type audit](#type-audit).* Partly. Justified boundaries: raw token → token (extent versus category), token → event (trivia), green → red (Rowan), builder → compiled dialect (validate once), parse error → diagnostic (one model for all stages). Not justified, now gone: `TreeSink` and the extra parse entry points (M5-02), the duplicated 1024 (M5-03), `TokenClassification` and the public `Scanner`, `RawToken` and `RawKind` (M5-04). `Name` versus `NodeName` and the `Symbol` re-exports were audited and kept, with reasons in the list.

**Why are there `parse` and `parse_with_recovery`?** There was a `parse_with_recovery` that always returned a tree plus errors (what an editor needs) and a `parse` that was the same call plus `into_result()`. Since M5-02 there is one: `parse(..) -> Parse`, and `.into_result()` gives the `Result`.

### Meaning

**Chronicle types are not ADTs.** `chronicle-types::DataType` is one. The syntax model is not: `chronicle-views` nodes are newtypes around `SyntaxNode` with `Option` accessors, operators are tokens, and enums have `Other(SyntaxNode)` catch-alls. M7 adds the owned AST.

**Nothing knows what `a + b` means.** Correct. The parser uses the operator table to group `a + b` but the tree keeps only the token `+`; `BinaryExpr::operator()` returns that token. Nothing resolves `a` and `b`, nothing knows their types, and nothing knows what `+` does for those types. Needed: `BinaryOp::Add` in the owned AST (M7), binding (M7), types with operator signatures per dialect (M8). Typing was missing from the earlier plan.

**How would someone write predicate pushdown or other optimisation rules?** Not on today's structures, and not inside Chronicle: optimisation needs a logical plan, which Chronicle deliberately does not implement. Chronicle's job is to make one buildable on top: a complete, typed, public semantic model (see [Building a planner on Chronicle](#building-a-planner-on-chronicle)). Pushdown rules then live in the third party's planner.

**Why not a graph for nodes and relationships?** Syntax is a tree by nature (one parent per token, children in source order), and losslessness depends on that. Relationships are a graph and live in the semantic model: references → definitions, relations → the relations they read, output columns → input columns (lineage). The graph points into the tree by span.

**There is no equality. How would the compiler know two kinds or two expressions are the same, or partly the same?**

| Thing | `==` means today | Problem |
|---|---|---|
| `SyntaxKind` | same number | a dialect kind's number is per dialect |
| `GreenNode` | same kinds and text, including whitespace | `a+b` != `a + b` |
| AST views | same node in the same tree | two separate `a + b` are never equal |
| `DataType`, `Role` | structural / same variant | fine |

The owned AST (M7) gives *written* equality and hashing, ignoring spans; the semantic model gives *meaning* equality after binding, returning a certainty rather than a bool, with no commutativity (D24). Meaning equality is defined within one engine. "Partly the same" (same shape, different constants) can be built on top as a normalising visitor when a rule needs it.

### Dialects

**Rethink dialect-as-data; what can we learn from sqlparser-rs?** Decided: the hybrid model. See [Dialect model](#dialect-model) and [What we take](#what-we-take-from-sqlparser-rs-and-dbt-fusion).

**"From a config file entry through the same `FromStr`": what config file?** `"sqlite".parse::<Dialect>()` works through `FromStr`, and a wrong name lists the valid ones. The config file was a planned `chronicle.toml`; it never existed and TOML is dropped, so the wording is removed. *(Under review 13 December 2026: grooming items 4 and 5.)* `FromStr` also only knows built-in dialects (known gap). Project analysis is configured by the command line and the library API (roadmap M7).

**Dialect extensions use a lot of free strings.** Yes: `Word::other("PRAGMA")`, extension names linked by `name!("pragma_value")` at two ends, private kinds by `node_name!("Pragma")`, and expectations as prose (`cx.expected("a number after the sign")`). The macros check spelling, not that both ends of a link match. The dialect model proposal removes all of them except custom words, which become `kw!` values checked once.

**TOML and JSON.** *Under review 13 December 2026: grooming items 4 and 5.* Dropped (not parked): no dialect files, no `chronicle.toml`, no rule notation, no `--format json`, no serialised tree. See [decisions.md](decisions.md).

**Revisit `Parse`/`LineIndex` and the typed CST views.** `Parse` storing the green tree, `FileId` and `LineIndex` are right and stay. The typed views over the CST are right for editors and lints but not enough for meaning; decided: keep them and add the owned AST (M7).
