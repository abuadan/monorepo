# Chronicle: critic's report

Scope: the working tree on branch `chronicle-roadmap` at 14 Dec 2026, with uncommitted M20-02 and D90 work. Everything was read-only. I ran these checks myself:

- `cargo test --locked -p 'chronicle*'`: 479 pass, 0 fail.
- `cargo clippy --locked -p 'chronicle*' --all-targets`: clean.
- I built `chronicle-cli` in debug and release and ran it on hand-written SQL in the scratchpad.

Each finding is marked **[V]** (I checked it in code, docs or by running it) or **[I]** (my inference). Severities are critical, high, medium or low.

---

## 1. Chronicle as a whole

**1.1 The docs say much more than the code does. [V] Critical.**

- README.md:27 says "The parser half is complete".
- roadmap.md:10 lists "a minimal Postgres". The M20 row says a user will "parse any Postgres file".
- The code's own ratchet tells a different story. `chronicle-benchmark/corpus/upstream/accepted.txt` accepts 62 of 615 upstream sqlparser-rs cases:
  - Postgres: 20 of 207
  - Snowflake: 29 of 278
  - BigQuery: 2 of 40
  - Databricks: 5 of 45
  - Hive: 6 of 45
- Chronicle's own Postgres corpus (`corpus/postgres.jsonl`) has **2 entries**.
- I ran `chronicle --check --dialect postgres` on one-line everyday Postgres statements. These all fail to parse:
  - `INSERT … ON CONFLICT … DO NOTHING`
  - `UPDATE … RETURNING *`
  - `SELECT DISTINCT ON (a)`
  - `ILIKE`
  - `count(*) FILTER (WHERE …)`
  - `FROM t, LATERAL (SELECT 1) s`
  - `CREATE INDEX`
  - `CREATE FUNCTION … $$ … $$`
  - `GRANT SELECT ON t TO bob`
  - `SELECT … FOR UPDATE`
  - a column `REFERENCES u(id) ON DELETE CASCADE`

  Meanwhile `SELECT a::int` is accepted under `--dialect ansi`.
- Fix: replace "the parser half is complete" with the real ratchet numbers. Don't quote "any Postgres file" until a real-world corpus is above roughly 90%.

**1.2 Architecture has run far ahead of the product. [V] Critical.**

- Chronicle has 90 decisions, 16 of which already carry a "*Replaces*" line. It has 12 milestones, 16 R-rules, a 295-line glossary and a 636-line design.md.
- All of that sits over a binder that resolves only table names (see 7.1). The decisions log is 18 days old: the first chronicle commit is 2026-11-27, and the dated history runs "November to 14 December".
- Fix: freeze new decisions until M22 ships a user-visible column checker.

---

## 2. Aims

**2.1 The aims spread across five products. [V] High.**
README.md:9-15 lists five aims:

- a compiler-grade checker;
- building blocks for tool authors;
- a multi-environment catalog with statistics;
- lint, comparison and migrations;
- cheap third-party dialects.

On top of that, it wants a language server, Postgres connectors, SARIF, Parquet output and drift detection. Each of these is a whole project elsewhere (SQLMesh, sqlglot, sqruff/SQLFluff, Squawk/Atlas, Datafold/Recce). Nothing ranks one aim above the others.

**2.2 Two documents describe two different products. [V] Medium.**

- `.scratch/chronicle-opportunities/research.md` (lines 1-40) frames the opportunity as "a neutral change-safety layer for data warehouses" for "small teams" who "adopt it read-only in a day".
- README.md:3-7 frames Chronicle as "the bottom layer … the way programs are built on Rust", for everyone, including engine authors building planners.

These lead to different first users and different milestone orders. Fix: choose one first user and rank the aims around them.

**2.3 "Cheap new dialects" is not what the first hook needed. [V] High.**

- design.md:164 promises "tens of lines" and "no fork". D74 adds "needs no Chronicle release".
- The first real hook (SQLite `PRAGMA`) still needed a change to core: `Expectation::LiteralOrWord` and `Expectation::Number` were added to the core enum (`chronicle-dialect/src/expectation.rs`). The M20-02 Answer records this as "`Number` and `LiteralOrWord` added".
- `LiteralOrWord` is documented as "such as a `PRAGMA` value". That is a dialect's construct leaking into core vocabulary.
- A third-party author can't add a variant. They would have to use `Expectation::Named(Box<str>)`, a prose fallback that design.md:222 says does not exist (see 7.3).
- Fix: an open, typed expectation that a dialect can define, or a rule that hooks only use composed `OneOf` terminals.

---

## 3. Roadmap

**3.1 Unrealistic scope for one developer. [I, with the ticket counts verified] Critical.**

- M20 to M31 is 12 milestones. M23 to M31 have only a spec.
- M20 alone has 12 tickets. One of them, M20-07, includes "the Postgres syntax the corpus needs … the exact list is this ticket's first output", plus `LowerHook`, `Lowering` and `Extension` declarations. That is a full Postgres grammar plus lowering, in a single ticket.
- After that come M22 (13 tickets), a type system (M23), a catalog with property definitions and lineage (M24), five output formats including Parquet (M25), lint families (M26), three migration tools (M27), DB connectors (M28), environment diff (M29), an LSP (M30) and federated multi-engine (M31).
- The git history shows a single author with AI co-authoring.
- Fix: cut to M20, M21 and M22 plus a tiny LSP. Move M24 to M31 to "later" until there are users.

**3.2 A third of M20 changes no behaviour. [V] High.**

- M20-10's goal says "Behaviour does not change".
- M20-11 and M20-12 say "harness and corpus results are unchanged".
- M20-09 was grooming.
- So 4 of 12 M20 tickets are internal re-layering before any user gain. The order in M20/spec.md, "02 → 09 → 10 → 11 → 12 → 03", puts the purity work (word-free engine, ANSI as a dialect) *before* the Postgres coverage that M20 is meant to deliver (07).
- Fix: do 07 and 08 (real Postgres coverage) before 10, 11 and 12.

**3.3 Data engineers get no usable dialect until M31. [V] High.**

- Only Postgres becomes a full dialect before M31 (roadmap.md: "M31 … a second full dialect"; Q4 "Which full dialect follows Postgres" is open).
- Yet the README's first user is the "Analytics or data engineer", and M22's done-when is "a dbt `target/run/` project".
- [I] dbt projects run mostly on Snowflake, BigQuery and Databricks. Chronicle's Snowflake accepts 29/278 upstream cases and BigQuery has no dialect at all.
- Fix: choose the second dialect now, by where your target users run.

**3.4 M20's done-when can be met by choosing the corpus. [V] High.**

- M20-07's done-when is "the Postgres corpus lowers with no `DialectSyntax`".
- M20-08 grows that corpus "where 07 needs coverage".
- So the target is picked by the work it measures, and today it has 2 cases.
- Fix: fix the corpus in advance. Use a named external set (pg regression tests, pg_dump of a known schema, or a named dbt project) with a percentage target.

**3.5 M22 likely needs M23. [I] Medium.**

- M22's sample output binds `SELECT sum(amout) FROM orders` and promises output columns, `*` expansion and the operator tree.
- But function signatures and return types (built-in declarations) are "designed in M23" (design.md, "Built-ins and types … M23 designs these").
- Either half of M22's facts are `Unknown`, or M23 work leaks into M22.

---

## 4. How the roadmap is carried out: churn, rewrites and docs-to-code ratio

**4.1 Built, then condemned, within 10 days. [V] High.**

- On 2026-12-04 a long run of commits built the `Rule` interpreter: "W7 slice 4: expression forms as spec data", "slices 5 and 6: joins … as spec data", "ParserExtension trait and registered extensions".
- On 2026-12-13, D73 decided "Hooks replace the old `Rule` interpreter".
- `chronicle-dialect/src/spec.rs` (1413 lines) and `syntax.rs` (790 lines) are now slated for deletion (M20-03).
- Milestones were renumbered from M0–M15 to M20+ (D70). Code still cites the dead numbers: see 7.2.

**4.2 M20-02 was superseded the day it was resolved. [V] High.**

- M20-02's Touches (issues/02-syntax-hook-tracer.md:17) puts "a public `ParserApi`" in `chronicle-parser`.
- The implementation put it in `chronicle-dialect/src/hook.rs`, behind a public `HookEngine` trait, public `hook::run` and `ErrorId(pub usize)`. hook.rs:24 explains: "`ParserApi` lives here rather than in the parser because the parser depends on this crate".
- The ticket's own Answer says the placement "is superseded by D90 and moved by 10". M20-10 then deletes `HookEngine`, `hook::run` and `ErrorId`.
- So the ticket was closed knowing its API would be rewritten next.

**4.3 Three parsing mechanisms now coexist. [V] Medium.** The engine dispatches over:

- interpreted `FormSpec`/`Rule`;
- string-named `ParserExtension` (`.extension(name!(..))`);
- `SyntaxHook`.

`grammar/engine.rs` `statement_at` chains forms with hooks. That is the reverse of R14 ("A change that adds a replacement deletes what it replaces in the same change"), postponed to M20-03.

**4.4 Prose outweighs code. [V] High (process).**

| Measure | Amount |
|---|---|
| Markdown words in `rust/crates/chronicle*` | ~26,200 |
| Markdown words in `.scratch/chronicle*` | ~45,700 |
| Non-blank, non-comment Rust lines (tests included) | ~23,750 |

- Roughly 3 words of planning prose per line of code.
- Last five commits: about 9,500 changed markdown lines against about 1,000 changed `.rs` lines (c57cf88, c0f6855 and 3de208a are 0 `.rs` lines).
- The grooming ticket 09 alone is 451 lines.
- D44 "Rewrite, don't patch" requires whole-document rewrites whenever docs drift, which guarantees more of this.
- Fix: drop D44, and limit design.md to what exists plus the next milestone.

---

## 5. How the code fits together

**5.1 Too many crates for the size. [V] Medium.**

- 17 crates for about 26k lines including tests. `chronicle-types` is 164 lines, `chronicle-syntax` 304, the facade 210.
- D90 adds `chronicle-language` and deletes `chronicle-dialect`. Rows exist for an unnamed checks crate and an unnamed LSP crate.
- Each crate costs a Cargo.toml, a mirrored BUILD.bazel (D83) and a crate-map row (D27).
- Fix: merge syntax into lexer and parser, and types into ast, until there's a second consumer.

**5.2 Dependencies point the wrong way. [V] Medium.**

- `chronicle-source` is the bottom crate, whose row says "must not … know about SQL". It depends on `chronicle-lexer` for `SourceText` and `TextRange` (`chronicle-source/src/*.rs:21`, `use chronicle_lexer::{SourceText, SourceTooLarge, …}`). Validated source text belongs below the SQL lexer, not in it.
- The parser depends on `chronicle-dialect`, which forced the `HookEngine` inversion in 4.2. The docs admit this (D90 *Replaces*).
- `chronicle-binder` and `chronicle-catalog` have dev-dependencies on `chronicle-dialects`, the top-level built-ins. D90 forbids this outside integration tests.

**5.3 The plan for D90 contradicts itself. [V] Low.**

- design.md:33 crate map: `chronicle-language` owns "(`Word`, `Keyword`, `Symbol`, `Name`)".
- M20-10 Touches: language gets "(`Word`, `Keyword`, `Name`)".
- `Symbol` lives in `chronicle-lexer` today (commit 7da2ca4 "Symbol lives in chronicle-lexer"). Moving it to language would make the lexer depend on language.

**5.4 Planned: core catalog depends on network transport. [I] Medium.**

- design.md's dependency diagram has `catalog -.-> connect`, and "The catalog's ingestion calls `chronicle-connect`".
- So a core crate would pull in database drivers. That conflicts with D22 ("core holds only what … understanding SQL needs").
- Fix: ingestion on top, writing declaration SQL. D29 already says data arrives as SQL.

**5.5 The CLI bypasses its own facade. [V] Low.** `chronicle-cli/Cargo.toml` depends on `chronicle` *and* `chronicle-ast`, `-binder`, `-catalog`, `-diagnostics` and `-dialects` directly. The facade isn't enough even for Chronicle's own front end.

---

## 6. Ease of use

**6.1 Writing a hook is verbose and repeats itself. [V] Medium.**

- In the `PragmaStatement` hook (`chronicle-dialects/src/sqlite.rs:80-115`), the first word is given in `first_words()` and again in `p.expect(&Terminal::Word(Word::other("PRAGMA")))`. Every symbol needs `&Terminal::Symbol(Symbol::Eq)`.
- `p.node::<Self>()` silently returns `SyntaxKind::Error` for a hook that isn't registered (hook.rs:226-228). The bug shows up as `Error` nodes in a tree, not as a build error. This contradicts design.md:164 "mistakes are compile errors where possible and build-time errors otherwise".

**6.2 The CLI is a set of mode flags, not subcommands. [V] Low.**

- `--query`, `--compile` (which prints a CST, not a compile), `--check` and `--project` are mutually exclusive modes.
- The planned interface is `chronicle --env dev` with no command (README.md). A planned LSP, inspect, migrations and refresh command will crowd this further.

**6.3 Three naming schemes for rules. [V] Medium.**

| Where | Rule name |
|---|---|
| Code | `chronicle::bind::unknown_table` |
| M22 spec:13 | `--allow unknown-column` |
| README.md:94 | `expect(habits.select-star, …)` |

Users will need these names for `--allow`, `--deny` and `expect`, so they must be stable (D8: "Each rule has a stable name"). None has been chosen.

---

## 7. Clear, clean code and claims that match it

**7.1 The "owned AST" is a table-name extractor, and the CLI says it checked everything. [V] Critical.**

- `chronicle-ast/src/lib.rs:238-248`: `Select` has only `from: Vec<FromItem>` and `not_checked` (subqueries only). It has no select list, WHERE, GROUP BY, HAVING, ORDER BY or any expression type. `ColumnDef.data_type` is a `String`.
- D2 says "Nothing is dropped". R15 says every part not analysed yet is `Unknown(NotChecked)` and counted. conventions.md says "Claims match the code … never as checked".
- I ran `chronicle --project "CREATE TABLE t (a int); SELECT nonexistent, f(q) FROM t WHERE zzz = 1 GROUP BY y ORDER BY w"`. It prints `checked 1 file(s): 0 error(s), 0 part(s) not checked` and exits 0.
- The roadmap's "Where the code differs from the decisions" table does not list this gap.
- Fix now, before M20-06: count every un-lowered clause as `NotChecked`, so the summary is honest.

**7.2 Code and user-facing messages cite milestones that no longer exist. [V] Medium.**

- `chronicle-binder/src/not_checked.rs:17` prints "`WITH` queries are not checked yet (planned in M7-04)". The CLI shows it to users. M7 was archived and renumbered (D70).
- `chronicle-ast/src/lib.rs:132,176-198` cites M8, M7-03, M7-04, M7-05, M7-08 and M6-03/M6-04.
- D44's whole-document rewrites never reached the code.

**7.3 The code breaks its own rules. [V] Medium.**

- **Prose fallback.**
  - design.md:222 says "every failure is a typed `Expectation` … there is no prose fallback". Ticket 02 requires "expectations use `Expectation`, not prose".
  - Yet `Expectation::Named(Box<str>)` exists (expectation.rs). The engine builds it from strings at `grammar/engine.rs:565,685,700,713`, including `"valid syntax for this construct"`.
  - R9 asks for typed fields "rather than strings".
- **`#[non_exhaustive]`.** R13 says public enums are exhaustive inside the workspace, and `#[non_exhaustive]` is revisited at first release. Yet `Expectation` (expectation.rs:12, new code), `Delimiter` and `RelatedKind` (`chronicle-parser/src/error.rs:86,115`) carry it, as do six spec structs (spec.rs:435-1069).
- **`unreachable!` for an impossible state.** R14 says such a type is split, not guarded with `unreachable!`. Yet `chronicle-lexer/src/lib.rs:715` has `RawKind::Candidate => unreachable!(…)`.
- **D75 "Names are shown as written".** `chronicle --project "SELECT * FROM t" --dialect sqlite` prints "`t` was read as `MAIN.T`; sqlite uses schema `MAIN`", while the dialect sets `.default_schema("main")` (sqlite.rs:42). Snowflake prints `PUBLIC.T`. The binder's own tests pin this (`chronicle-binder/src/tests.rs:494`).

**7.4 The PRAGMA hook gives a table name the wrong token kind. [V] Medium.**

- The test `pragma_called_with_a_bare_word` (sqlite.rs) pins `PRAGMA table_info(users)` with `users` as a `Keyword` token. `WAL` is a `Keyword` too.
- A table reference is therefore invisible to views, lowering and binding. The comment says the shape was kept because "the `Rule` interpreter produced" it, so a bad shape was frozen by a snapshot.
- The pragma name is also parsed as `NamePosition::Function`, which it isn't.

**7.5 Large files. [V] Low.** `chronicle-dialect/src/dialect.rs` is 1641 lines, `spec.rs` 1413 and `chronicle-parser/src/tests.rs` 3761 in one file.

---

## 8. Reliability

**8.1 A long expression aborts the process. [V] High.**

- `SELECT 1 + 1 + … ` with 100,000 terms aborts the debug binary; 200,000 terms aborts the release binary: `thread 'main' has overflowed its stack … fatal runtime error: stack overflow, aborting` (exit 134).
- 50,000 terms works. The nesting limit guards only recursion depth, not the left-deep `BinaryExpression` trees that a Pratt loop builds.
- This is an abort, not a panic: `catch_unwind` can't contain it. A language server (M30) would die on one generated file.
- Real generated SQL does build long `OR` and `||` chains.
- Fix: cap tree depth or build flat n-ary nodes; make tree walks and drops iterative; add a test at 1M terms.

**8.2 The invariant tests are weak. [V] Medium.**

- `chronicle/tests/invariants.rs:14-18` enumerates every string of up to 3 atoms from a 34-atom alphabet. The only keyword in it is `SELECT`.
- `FROM`, `WHERE`, `CREATE`, `PRAGMA` and the hook words never appear, so no hook path and no clause grammar is ever explored by generated input.
- There is no `cargo-fuzz` and no proptest anywhere (grep over `chronicle*` Cargo.toml, src and tests).
- conventions.md says "Generated inputs for invariants". This is the letter, not the spirit.
- Fix: grammar-aware fuzzing, with the corpus as seeds.

**8.3 Hook guarantees are overclaimed. [V] Medium.**

- hook.rs:14-15 says "a broken hook cannot stall the parse".
- The engine checks progress only after `hook.parse` returns (`grammar/engine.rs`, `run_hook`, `parser.position() == before`). A hook that loops without consuming tokens hangs forever.
- In the same function, an `ErrorId` the engine didn't issue is mislabelled as `HookMadeNoProgress` instead of being reported as an engine bug.
- `HookSlot` equality uses `Arc::ptr_eq` (hook.rs:318-322), so two separately built but identical dialects compare unequal.

**8.4 Bugs will grow along the roadmap. [I] High.**

- Every later milestone (catalog facts, comparison, lineage, migrations replay) consumes the owned AST.
- That AST is about to be redesigned (M20-06) and fed by a grammar being rewritten three times over (10, 11, 12 and then 03).
- None of those steps adds new real-world corpus coverage as a gate, so regressions in real SQL will only be caught by a 2-entry Postgres corpus and a 62-case ratchet.

---

## 9. Use cases: who needs this?

**[I] High.** Each README persona has a better-served alternative today:

| Persona | What they already have |
|---|---|
| Analytics engineer | dbt Fusion (compile-time column lineage, static analysis, LSP) and SQLMesh (column-level lineage, environments, plan/diff, breaking-change detection) |
| Tool author | sqlparser-rs (very wide dialect coverage, owned AST, `Visit`, `Display`, spans); sqlglot (30+ dialects, qualify/optimizer, lineage); `pg_query.rs`/libpg_query (100% Postgres-accurate parse trees) |
| Dialect or engine author | DataFusion's SQL planner on sqlparser-rs |

Chronicle's real differentiators are a lossless CST, D10 certainty and "unknown is not wrong". Those are niche features. Today the code shows the opposite of D10: a table it can't see is reported as an `error[chronicle::bind::unknown_table]`, which contradicts README.md:9 "never reports it as wrong". The README's own example output at lines 51-58 shows exactly that error.

---

## 10. The possible ecosystem

**10.1 The two closest competitors are missing from the analysis. [V] High.**

- design.md:622-636 "What we take from sqlparser-rs, DataFusion and dbt Fusion" never mentions **sqlglot** or **SQLMesh**. A grep over `rust/crates/chronicle/*.md` finds no match.
- Those two cover dialect breadth, qualification, lineage, environments and diffs: Chronicle's M22, M24 and M29.
- Also missing: **sqruff/SQLFluff** (against M26 lint), **Squawk** and **Atlas** (Postgres migration lint, against M27), and **libpg_query** (a correct Postgres parser, against M20).
- Fix: write the "why not sqlglot + SQLMesh" paragraph. If it can't be written convincingly, narrow the aims.

**10.2 Low switching value. [I] High.**

- sqlparser-rs already parses most of the cases Chronicle rejects; the ratchet corpus is literally its test suite, of which Chronicle accepts about 10%.
- A tool author choosing Chronicle gives up dialect breadth in exchange for a lossless CST.
- A data engineer gets table-only binding in one Postgres-like dialect.
- [V] There is no external release, no published crate, and `#[non_exhaustive]` is deferred "to first external release" (R13), so nobody can depend on it yet.

---

## The 7 most damaging flaws, ranked

1. **The docs claim far more than the code does. [V] Critical.** README.md:27 says the parser half is complete; the M20 row promises "any Postgres file". Reality: 62/615 upstream cases accepted (Postgres 20/207), a 2-entry own Postgres corpus, and `ON CONFLICT`, `RETURNING *`, `ILIKE`, `DISTINCT ON`, `FILTER`, `LATERAL`, `CREATE INDEX`, `CREATE FUNCTION` and `GRANT` all fail. *Fix:* state the measured coverage, and gate M20 on a fixed external Postgres corpus with a percentage target.
2. **The CLI reports unchecked SQL as checked. [V] Critical.** `Select` has no select list, WHERE, GROUP BY or expressions (`chronicle-ast/src/lib.rs:238-248`). `--project` on a query full of bogus columns prints "0 error(s), 0 part(s) not checked" and exits 0. This breaks D2, R15 and "Claims match the code", and the roadmap's divergence table omits it. *Fix:* count every un-lowered clause as `NotChecked` now.
3. **Scope against capacity. [I] Critical.** 12 milestones (LSP, connectors, three migration tools, five output formats, environment diff, federation) for an 18-day-old, single-author codebase with ~24k lines. 4 of 12 M20 tickets are behaviour-neutral re-layering, ordered before Postgres coverage (M20 spec, "02 → 09 → 10 → 11 → 12 → 03"). *Fix:* cut to M20, M21 and M22 plus a thin LSP; do 07 and 08 before 10, 11 and 12.
4. **Process overhead and churn. [V] High.** About 72k words of prose against about 24k lines of Rust. Three docs-only commits in the last five. A `Rule` interpreter built on 4 Dec and condemned on 13 Dec, and still in the code beside `ParserExtension` and `SyntaxHook`. M20-02 placed the API against its own ticket (issues/02:17 vs hook.rs:24) and was declared superseded in its own Answer. *Fix:* stop D44 whole-document rewrites; one-page specs; no decision without code.
5. **No positioning against sqlglot, SQLMesh, libpg_query, Squawk or sqruff, and data engineers get no usable dialect until M31. [V/I] High.** Only Postgres becomes full before M31, and Q4 (the second dialect) is undecided, while the first persona is a dbt user. *Fix:* write the competitive case and choose the second dialect by where users are.
6. **A stack-overflow abort on long expressions, and weak generated tests. [V] High.** 100k (debug) or 200k (release) `+` terms cause exit 134. The invariant generator only explores 3-atom strings with `SELECT` as its only keyword, and there is no fuzzing. "A broken hook cannot stall the parse" is false for a hook that loops. *Fix:* depth caps, iterative walks, grammar-aware fuzzing.
7. **Contradictions between decisions, docs and code. [V] Medium-high.**
   - The extensibility promise broke on its first hook: the core `Expectation` gained a PRAGMA-specific variant.
   - The prose fallback `Expectation::Named` exists despite design.md:222.
   - `#[non_exhaustive]` breaks R13.
   - D10's "unknown is not wrong" against the `unknown_table` error.
   - D75's "names shown as written" against `MAIN.T`.
   - Users see messages citing the dead milestone "M7-04".
   - Three rule-naming schemes.
   - design.md:241 lists `::` as an ANSI operator while roadmap Known gaps calls that a bug.

   *Fix:* a single consistency pass, scripted where possible (grep for `M[0-9]-`, `non_exhaustive`, `Named(`), and a CI check that rejects milestone numbers in user-facing strings.
