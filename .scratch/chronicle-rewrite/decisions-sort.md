# Step 1a: sorting the old decisions.md entries (N1 to N4 decided; table awaiting approval)

Every entry in today's `rust/crates/chronicle/decisions.md` that is not D1 to D24, sorted into one group:

- **Covered**: folded into the named D entry.
- **Reversed**: becomes a "Replaces" line in the named D entry.
- **Standing**: still true and not covered; gets a new number (D71 onwards, listed at the end).
- **Detail**: implementation detail, not a decision; moves to the named crate doc, conventions.md or design.md.
- **History**: no longer true and nothing replaces it as a rule; left to git history.
- **Decide**: conflicts with a grooming decision or was left open; needs the user (listed at the end).

## 14 December 2026: ownership clarifications

| Old entry | Group | Target |
|---|---|---|
| Rule switches: `--allow`/`--deny`, last one wins | Covered | D8 |
| ANSI SQL apart from dialect syntax and core meaning | Covered | D43 (with D23) |
| Access and description statements split M7-12 / M11-01 | Covered | D15, D17, D50 (ticket split is redone by D69) |
| Open type mechanism before casts | Detail | M23 spec |

## 13 December 2026: name equality and statement recovery

| Old entry | Group | Target |
|---|---|---|
| Two spellings of the same name are equal | Standing | D75 |
| Stray punctuation does not hide the next statement | Standing | D78 |

## 12 December 2026: owned AST, catalog and binder (M7-01)

| Old entry | Group | Target |
|---|---|---|
| Crate names (`chronicle-ast`, `chronicle-views`, `chronicle-binder`, `chronicle-catalog`) | Covered | D27/D35 crate map |
| Relation keys with `Qualifier::SessionDefault` | Reversed | D48 (every key fully qualified) |
| Default schema folded like an unquoted name | History | (moot) |
| `lower` takes the whole `Parse` | Detail | `chronicle-ast` docs |
| Only `CREATE TABLE` lowers | History | superseded by D2 (M20) |
| `InMemoryCatalog` in key order | Detail | `chronicle-catalog` docs |
| Listing every relation is the default | Covered | D10 items 6, 7 (`Complete` / `AtLeast`) |
| `Model::key` returns `Result`, branded ids | Detail | `chronicle-binder` docs |
| `chronicle --project <PATH|SQL>` behaviour | Reversed | D52, D49 (CLI shape redone in M21) |
| CTEs `NotChecked` until M7-04 | History | superseded by M22 |
| A parse error belongs to a statement only if... | Standing | D78 |
| Bracketed query bodies unwrapped | Detail | `chronicle-ast` docs |
| Nothing is dropped | Covered | D2 (with D10 `NotChecked`) |
| Dialect-added syntax reported by name | Covered | D23 item 7 |
| `CREATE TABLE` column lists kept, `REFERENCES` bound | Covered | D7, D11 |
| A subquery's span includes its parentheses | Detail | `chronicle-ast` docs |
| `name_parts` validated 1 to 3 | Detail | `chronicle-dialect` docs |
| Snowflake keeps `PUBLIC` | Reversed | D50 |
| "Did you mean" rules | Standing | D77 |
| Name folding is ASCII only | Standing | D75 |
| Built-in dialects written against `chronicle-authoring`; `chronicle` is the top facade | Standing | D74 |
| The environment is always stated | Covered | D46 |
| Dialect default schemas no longer fill names | Covered | D50 |
| Follow-ups (`Model::key`, authoring crate) | Detail | crate docs |
| An unknown table lists every same-named table | Standing | D77 |
| Text between statements kept as `Statement::Error` | Standing | D78 |
| Quoting is a dialect rule (path quotes, unwritable names noted) | Standing | D75 |
| Listing is the default; not listing is an opt-out | Covered | D10 items 6, 7 |
| The `--project` summary shows every count | Covered | D2 (counts) and D59 (`text` format) |
| No scaffolding: `added_constructs` | Detail | `chronicle-parser` docs |
| A bracketed unchecked part is reported at the whole part | Detail | `chronicle-ast` docs |

## 12 December 2026: identity in the semantic model

| Old entry | Group | Target |
|---|---|---|
| Ids inside a run, keys across runs | Standing | design.md (identity) and D79 |
| CTE steps persisted, lineage compared between commits | Covered | D37 (state files), D26 |
| Unnamed parts keyed by position, fingerprint beside | Covered | D24 item 4, D37 |
| The summary records which step produced each part | Covered | D19 via D28 |

## 12 December 2026: Postgres, dollar quoting, folding (M6-02)

| Old entry | Group | Target |
|---|---|---|
| Dollar quoting is a dialect choice | Standing | D73 |
| `Fold` lives on `Dialect` | Standing | D75 |
| `postgres.rs` stays minimal | History | superseded by M20 |
| The registry lists `standard` first | Detail | `chronicle-dialects` docs (`ansi` first after M20) |

## 12 December 2026: built-in dialects (M6-01)

| Old entry | Group | Target |
|---|---|---|
| Built-ins in `chronicle-dialects`, one file each, against the facade | Reversed in part | D74 (against `chronicle-authoring`) |
| The CLI looks dialects up in a `Registry` | Detail | `chronicle-dialects` / `chronicle-cli` docs |
| Snowflake POC becomes `snowflake` | History | |
| Facade invariants run over every built-in dialect | Detail | conventions.md (testing) |

## 12 December 2026: Cargo and Bazel (M5-01)

| Old entry | Group | Target |
|---|---|---|
| Bazel run and kept in step with Cargo | Standing | D83 |
| One lint configuration for both builds | Standing | D83 |
| Workspace cleanup | History | |

## 6 December 2026: vertical slices, Postgres first, tickets

| Old entry | Group | Target |
|---|---|---|
| Milestones are vertical slices | Covered | D70 |
| Renumbered milestones | Reversed | D70 |
| Lints right before the editor, switchable | Reversed / covered | D70 (order), D8 (switches), D52 (config file now exists) |
| Order fixes | Reversed | D70 |
| M7 needs only the registry and minimal Postgres | History | |
| Postgres first | Covered | D43 |
| `rayon` approved | Standing | D84 |
| Outputs go in a queryable manifest | Reversed | D37, D60 |
| dbt checked through built output (`target/run/`) | Covered | D58, corrected to `target/run/` (N2) |
| Tickets in `.scratch/chronicle-mNN-<name>/` | Covered | D69 |

## 5 December 2026: direction

| Old entry | Group | Target |
|---|---|---|
| Aims | Reversed | D1, D22 |
| No logical planner or optimiser | Covered | D14 |
| Add an owned AST lowered from the CST | Covered | D21 |
| Hybrid dialect model | Standing | D73 |
| Built-ins one file each; own dialect without a release | Standing | D74 |
| Add expression typing | Covered | D4 to D6, D11 |
| "Dialect" is the one name | Detail | GLOSSARY.md |
| The command line is the project configuration | Reversed | D52 |
| Crates: CLI is the one entry point, facade only | Covered | D35 (front ends; nothing depends on the CLI) |
| Crates: catalog does no I/O, holds statistics | Reversed | D31, D30 |
| Crates: `chronicle-lineage` | Reversed | D26, D35 |
| Crates: `chronicle-migrate` crate and binary | Reversed | D57 |
| Crates: `chronicle-lint` | Covered | D35 |
| Crates: dependency directions | Reversed | D30, D35 |
| Models unordered, migrations ordered; three passes | Standing / Detail | D79 (unordered, top to bottom in a file); passes to design.md |
| Migration ordering and file kinds (Flyway `V`/`R`/`U`, down files, `R__` last) | Standing | D88 |
| `CREATE OR REPLACE` in migrations is a `Replace`; plain `CREATE` of an existing object is an error | Standing | D88 |
| Two project files creating the same object is an error | Covered | D34 as amended (N4) |
| Schema changes belong in migrations | Standing | D89 (N1) |
| Per-file context read top to bottom | Covered | D48 |
| Temporary tables scoped to their file | Standing | D79 |
| Schema snapshots compared, not stacked; dump readers | Standing | D87 (N3) |
| Snapshot as a migration baseline (open) | Open item | roadmap.md (M27), not a decision |
| Rerun-safety lints (guards, only where supported, with a fix) | Covered | D63, D8 habits; guard list to M26 spec |
| Placeholders are opaque tokens, `--placeholder` option | Reversed | D57 (values per environment, style from the tool kind); psql `:var` note to M27 spec |
| Function bodies (SQL checked, procedural consumed, scripting per dialect) | Standing | D80 |
| Dynamic SQL in three tiers | Standing | D81 |
| Hooks replace the `Rule` interpreter | Standing | D73 |
| `--custom FILE.rs` waits; a dialect may be a crate | Standing | D74 |
| TOML and JSON dropped | Reversed | D52, D59 |
| Take from sqlparser-rs, DataFusion, dbt Fusion | Detail | design.md |
| Documentation restructured | History | (D44) |

## 4 December 2026: dialects, grammar, diagnostics (M2 to M4)

| Old entry | Group | Target |
|---|---|---|
| Dialects built with a builder, validated once | Standing | D73 |
| The parser holds only structural words | Standing | D73 |
| Roles versus private kinds | Covered | D23 (building blocks vs `Extension`) |
| Operator precedence is relative | Standing | D73 |
| Operators, names and words are types | Detail | `chronicle-dialect` docs |
| Identifier quoting and subscripts per dialect | Standing | D75 |
| `SyntaxKind` is an open `u16` | Detail | `chronicle-syntax` docs |
| `Parse` stores the green tree and its dialect | Detail | `chronicle-parser` docs |
| Name policy: small reserved list, full SQL:2023 list as a lint | Standing | D82 |
| `miette` removed; one diagnostic model | Standing | D85 |
| Spec enums are exhaustive | Detail | conventions.md |
| `MAX_DEPTH`, lookahead, module size, performance note | Detail | `chronicle-parser` docs |
| Reference engines are optional test oracles | Standing | D86 |

## 4 December 2026: safety and foundations (M0, M1)

| Old entry | Group | Target |
|---|---|---|
| Trivia placed by the sink | Detail | `chronicle-parser` docs |
| A token with a lexical error stays in the tree | Detail | `chronicle-parser` docs |
| `SourceText` proves `u32` offsets | Detail | `chronicle-source` docs |
| Leading- and trailing-dot numbers | Detail | `chronicle-lexer/LEXING.md` |
| Names are always identifier tokens | Detail | `chronicle-lexer/LEXING.md` |

## November 2026: foundations

| Old entry | Group | Target |
|---|---|---|
| CST-first with Rowan, handwritten recursive descent | Standing | D71 |
| The caller chooses the dialect; the scanner has no policy | Detail | `chronicle-lexer/LEXING.md` |
| Spans are half-open UTF-8 byte ranges | Standing | D72 |
| Keyword baseline (SQL:2023) | Detail | `chronicle-dialect/KEYWORDS.md` |
| The corpus is a baseline, not a parity target | Standing | D86 |
| The sqlparser-rs corpus is a ratchet | Standing | D86 |
| Rust lexer suffixes not adopted | Detail | `chronicle-lexer/LEXING.md` |
| Short SQL-local names | Detail | conventions.md |

## New numbers for standing entries

- **D71 CST-first.** Rowan CST, handwritten recursive-descent grammar emitting events; the CST is the lossless
  source of truth and not a persistence format.
- **D72 Spans** are half-open UTF-8 byte ranges; mapped spans (D57) point back to original text.
- **D73 Dialect model.** Hybrid: data for what is tabular (lexing options incl. dollar quoting, words,
  operator levels placed relatively, set operators, clause order), typed Rust hooks for grammar, lowering and
  functions; hooks replace the `Rule` interpreter (accepted loss: tools see only a hook's first words);
  dialects come from a builder validated once; the parser holds only structural words.
- **D74 Where dialects live.** Built-ins in `chronicle-dialects`, one file each, written against
  `chronicle-authoring`; `chronicle` is the top facade; a user's dialect needs no Chronicle release: a custom
  binary through `chronicle_cli::run` first, `--custom FILE.rs` later; a dialect may be a crate; Chronicle
  never builds a user's crate.
- **D75 Names.** Folding is a dialect property, ASCII only; two spellings of the same name are equal; quoting
  (one part or a dotted path) and subscripts are dialect rules; names are shown as written.
- **D77 Unknown-name help.** "Did you mean" tiers (same schema, same catalog, anywhere), suggestions that key
  back to exactly that object; an unknown table lists every same-named table; a similar name the dialect
  cannot write is noted, not suggested.
- **D78 Parser recovery.** Stray punctuation does not hide the next statement; a parse error belongs to a
  statement only if it starts inside it or right after it; text between statements is kept as
  `Statement::Error`.
- **D79 Unordered models.** Project files are unordered; statements inside a file run top to bottom;
  temporary tables are scoped to their file and shadow permanent ones (Snowflake `TRANSIENT` is not
  temporary); typed ids inside a run, `ObjectKey`s across runs.
- **D80 Function bodies.** `LANGUAGE sql` and `BEGIN ATOMIC` bodies checked as SQL; procedural bodies one
  unchecked unit for now; other languages opaque; top-level scripting belongs to the dialect's grammar.
- **D81 Dynamic SQL in three tiers.** A constant `EXECUTE` string is parsed as an embedded source with mapped
  spans and checked; constant parts joined with run-time parts are checked with the run-time parts as
  placeholders; a bare variable is unchecked. Snowflake and BigQuery `EXECUTE IMMEDIATE` first.
- **D82 Reserved words.** A small structural reserved list by default; dialects tighten it; the full SQL:2023
  list is a lint.
- **D83 Builds.** Bazel is run and kept in step with Cargo; one lint configuration for both.
- **D84 `rayon`** is approved for parallel parsing.
- **D85 One diagnostic model**: `chronicle-diagnostics` (`miette` removed).
- **D86 Corpus and oracles.** The corpus is a baseline, not a parity target; the sqlparser-rs corpus is a
  ratchet (`accepted.txt` fails on any change); reference engines are optional test oracles, never a runtime
  dependency.
- **D87 Schema dumps are observed sources.** A committed `pg_dump --schema-only` or `structure.sql` is
  declared per environment and engine in `chronicle.toml` with the time it was taken (`snapshot`, `taken`),
  provenance *observed*, `Complete` for the schemas it contains. The dialect's dump reader skips client
  meta-commands and `COPY ... FROM stdin` data, honours `SET` and `set_config('search_path', ...)`, applies
  `ADD CONSTRAINT`, `OWNED BY` and defaults, and treats `GRANT`/ownership per D15 and `COMMENT ON` per D17. It
  ranks like generated declarations (D34); a dump and a refresh of one environment that disagree are
  `Conflicting`. Refresh through a connector is the preferred path. A dump as a migration baseline stays an
  open item (roadmap, M27).
- **D88 Migration details.** Ordering by version then top to bottom; Flyway `V`/`R`/`U`, `.up`/`.down`, dbmate
  sections recognised; down and undo files are outside the forward sequence; repeatable `R__` migrations run
  after all versioned ones in name order; `CREATE OR REPLACE` of an existing object in migrations is a
  `SchemaChange::Replace`, a plain `CREATE` of an existing object is an error. Lives in
  `chronicle-migrations` tool kinds (D57).
- **D89 Schema changes belong in migrations.** A file that is not under a `migrations` rule and alters, drops
  or renames an object it does not define itself gets a core correctness finding ("schema change in a project
  file: move it into the migrations set") and the change is not applied to the catalog, because unordered
  files (D79) cannot give one answer otherwise. Exemption: changes to an object the same file defines,
  applied top to bottom (temporary tables, `DROP TABLE IF EXISTS x; CREATE TABLE x`). Level switchable (D8).

D76 is unused (dollar quoting folded into D73); numbers are kept stable once approved.

## Decided (14 December 2026)

- **N1** → D89 (core correctness rule, same-file exemption).
- **N2** → D58 corrected: dbt is checked through `target/run/` (the statements dbt ran, models as definitions),
  not `target/compiled/` (bare `SELECT`s). Written by `dbt run`/`dbt build`; incremental models appear as
  `merge`/`insert` writes.
- **N3** → D87.
- **N4** → D34 amended: two project files defining the same object is a correctness error naming both
  (identical definitions included, fix "keep one definition"); where they differ the object's facts are
  `Conflicting`, so dependents are `Unknown(DependsOn)` with one root. Redefinition inside one file and in
  migrations does not count. D34's `Conflicting` example becomes "two refreshes of one environment that
  disagree".
