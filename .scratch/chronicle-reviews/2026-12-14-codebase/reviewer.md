# Chronicle: balanced review (reviewer)

Scope: `rust/crates/chronicle*` (17 crates, about 25k lines of Rust), the docs in `rust/crates/chronicle/`, and the tickets in `.scratch/chronicle-m*/`, including the uncommitted M20-02 hook work and the D90 grooming. I marked each finding **[V]** when I checked it against code, docs or a command, and **[I]** when it is my inference.

## What I ran

- `cargo test --locked -p chronicle -p chronicle-*` in `rust/` finished with **479 passed, 0 failed** across 42 result lines [V]. conventions.md:30 says 477 tests in 40 binaries. The drift is small, and conventions.md:26 already says to re-run before quoting.
- `cargo clippy --locked --all-targets` on the same packages printed no warnings [V]. The workspace denies `warnings` and `clippy::all` (rust/Cargo.toml:167-172).
- I ran the built `target/debug/chronicle` read-only:
  - `--check --dialect sqlite` on a mix of `PRAGMA` statements and broken SQL gave three rustc-style errors with exact carets, a machine-applicable "remove the trailing comma" fix, and correct recovery across statements [V].
  - `--project` with `--dialect postgres` reported `no table named u` with the `public` note, which README.md:51 already says is going away [V].

---

## 1. Chronicle as a whole

**Strengths**

- **A real foundation is in place.** It has a lossless Rowan CST, a two-stage lexer, a Pratt parser that reads operator levels from the dialect, recovery, a nesting limit (chronicle-parser/src/parser.rs:39-68), one diagnostic model, typed CST views, a thin owned AST, a catalog and a binder [V].
- **Engineering discipline is unusually high for a pre-alpha.**
  - Error rules R1 to R16 are followed in the code (conventions.md:46-77).
  - Library crates warn on `unwrap`/`expect` (for example chronicle-binder/src/lib.rs:11).
  - Outside test modules, panics are limited to a few documented invariants [V]. I checked views, ast/lower, dialect.rs, cli, catalog and binder/suggest: no `unwrap`/`expect` before each `#[cfg(test)]`. The only ones are `unreachable!` at chronicle-lexer/src/lib.rs:693 and :715.
- **The decision record is coherent and cross-referenced.** It holds D1 to D90 with *Replaces* lines (decisions.md:3, 159). The crate map is the one source of truth (design.md:23-53), and the roadmap names the gaps (roadmap.md:16-28, 128-138) [V].

**Weaknesses**

- **The parser is less complete than the docs say (medium) [V].**
  - README.md:27 says "The parser half is complete", and roadmap.md:9 lists broad coverage.
  - Yet the sqlparser-rs upstream ratchet accepts only 62 of 615 cases: 20/207 Postgres, 29/278 Snowflake, 2/40 BigQuery (chronicle-benchmark/corpus/upstream/accepted.txt, counted by prefix).
  - The Postgres dialect is 80 lines (chronicle-dialects/src/postgres.rs), and the local `postgres.jsonl` corpus has 2 lines.
  - *Recommendation:* replace "complete" with measured numbers ("parses N% of the upstream Postgres corpus"), and track that number in the roadmap.
- **The AST and semantic layers are mostly still to come (expected, but worth saying plainly) [V].**
  - `Statement` has only `CreateTable`, `Query`, `NotChecked` and `Error` (chronicle-ast/src/lib.rs:99-108).
  - `Select` holds only `from` plus a list of `not_checked` parts. There are no expressions, projections or predicates (chronicle-ast/src/lib.rs:239-247).
  - `chronicle-types` is a closed `DataType` of 164 lines.
  - Everything in aims 1 to 4 of the README still has to be built.

## 2. Aims

**Strengths**

- The aims are clear and well bounded (README.md:7-15):
  - check SQL before it runs;
  - provide building blocks;
  - provide a per-environment catalog;
  - provide checks, comparison and migrations on top;
  - make dialects cheap to write.
- The non-goals are explicit: no optimiser (D14) and no writing to databases (D65).
- The **certainty model** is the distinctive idea and is thought through: `Known`/`Unknown(reason)`/`Conflicting`, typed reasons, propagation, root-cause ranking, and "unknown is not wrong" (D10, decisions.md:74-78). No tool in the comparison set has an equivalent [I].
- The D22 "which core aim needs this?" test (decisions.md:26) is a good brake on scope.

**Weaknesses**

- **The full set of aims is very large for the team and the stage (high, strategic) [I].**
  - The aims cover a compiler front end and a dbt-scale static analyser.
  - They also include a schema-drift and migration checker (Atlas or Squawk territory), a statistics catalog with connectors, SARIF/Parquet outputs and a language server.
  - Each is a product on its own. The docs specify them well (D54-D57, D36-D41, D59-D60), but the specification runs far ahead of the code.
  - *Recommendation:* name one **beachhead use case** and one user (the M22 "dbt `target/run/` project reports every unknown name", roadmap.md:59, is the best candidate). Treat M24 to M31 as options, not commitments, until that use case has users.
- **Aim 5 ("new dialects are cheap, no release needed") is in tension with D21/D90 (medium) [I].**
  - Binding differences may only be expressed through closed `BindingOptions` and declarations, with "no code escape hatch" (decisions.md:32, 54).
  - A dialect with a new binding quirk therefore needs a Chronicle release to add the option. Examples: Snowflake lateral column aliases, BigQuery implicit `UNNEST` correlation, MySQL's loose `GROUP BY`.
  - The docs accept this ("the vocabulary grows by real cases"), but README.md:13 should say it.
  - *Recommendation:* qualify aim 5 to "new *syntax* needs no release; new *binding semantics* need a core option". Seed `BindingOptions` from a survey of the 5 to 6 target engines before M22.

## 3. Roadmap

**Strengths**

- Each milestone ends with "a user can then …" (roadmap.md:34-47). Dependencies are stated ("Needs M22"), and open questions are gated to the milestone that needs them (Q1 to Q4, roadmap.md:97-126).
- Known gaps are listed as current wrong behaviour with a fix milestone (roadmap.md:128-138). That is honest and useful.

**Weaknesses**

- **M20 is overloaded (high) [V].**
  - It holds 12 tickets (`.scratch/chronicle-m20-base/spec.md:34-46`): the rename, typed hooks, a three-way crate split (10), engine places (11), and ANSI moved out of the parser (12).
  - It also covers deleting the interpreter (03), a source set with mapped spans (05), a new AST shape with `Visit`/`VisitMut`/`Display` (06), Postgres lowering hooks (07) and the corpus baseline (08).
  - Its "done when" is the whole Postgres corpus lowering with nothing dropped (spec.md:21), from about 10% acceptance today.
  - Most of the user-visible value (columns, types, project checks) comes only at M22 and M23.
  - *Recommendation:* split M20 into **M20a, the dialect layer** (09 to 12, 03: architecture with no user change) and **M20b, the Postgres AST** (06, 07, 08). Make M20b's exit a measured Postgres corpus percentage, not "any Postgres file". Pull mapped spans (05) into M27, the first milestone that needs more than one file per logical source, unless M22 really needs them.
- **The plans have churned a lot, which suggests decisions were made too early (medium) [V].**
  - Milestones M0 to M15 were archived and renumbered from M20 (D70).
  - D73 was rewritten by D90 a single ticket after it was implemented (decisions.md:48, 50-58).
  - The `ParserExtension` mechanism (commit 086e97e, 4 Dec) is already slated for deletion (M20-03).
  - Four of the last five commits change only docs or tickets ("no code changes happened", 2fc4995).
  - Grooming produces good decisions (M20-09 is excellent), but each detailed decision about M24 to M31 is a liability until code tests it.
  - *Recommendation:* freeze decisions for M23 and later at "direction" level. Groom them in full only when the milestone starts, as D69 already says for tickets.
- **The roadmap's first user is a dbt user, but dbt fidelity is pushed back (medium) [I].** D58 limits dbt to `target/run/` and leaves the mapping back to Jinja for "later". Errors that point at compiled SQL are a known adoption blocker (SQLFluff's dbt templater exists for this reason). *Recommendation:* M22-01's research ticket should decide early whether a minimal span mapping back to models is needed for adoption.

## 4. How it plans to implement the roadmap

**Strengths**

- **The process is strong.** It runs tests first, uses "delete as you go" (R14), and verifies with both Cargo and Bazel (D83, conventions.md:12-13).
- Tickets carry slice, touches, done-when and out-of-scope (for example `.scratch/chronicle-m20-base/issues/10-dialect-layer-split.md`).
- M20-10's plan is staged, so each step leaves tests green (10-…md:30). That is the right way to do a large mechanical refactor.
- **The tracer-bullet approach worked as designed.** M20-02 proved typed hooks on one construct, and in doing so exposed the layering flaw that D90 fixes (09-groom…md:11-20) [V].

**Weaknesses**

- **The layering in D90 is ambiguous about where binder and catalog sit relative to authoring (medium) [V].**
  - Dialect declarations (`Extension` binding needs, built-ins, statement effects) live in `chronicle-authoring` and are "read by binder, type checker, catalog" (design.md:199; decisions.md:54). So binder and catalog must depend on authoring.
  - But design.md:124 lists authoring's dependencies and the crates that depend on `chronicle-language`, and does not say binder and catalog depend on authoring.
  - Ticket 10 calls catalog and binder tests "tests below authoring" (10-dialect-layer-split.md:22).
  - The grooming notes say "Catalog, binder … build on top of what authoring defines" (09-groom…md:26).
  - If binder sits above authoring it can name `Dialect`, so "the binder cannot branch on the dialect" (D21) is enforced only by function signatures, not by crate dependencies.
  - *Recommendation:* settle this in the crate map before M20-07/M22. Either binder and catalog sit above authoring and a lint or test forbids `Dialect` in their APIs, or the declaration types move into a crate below the binder.
- **The test migration in M20-10 to M20-12 is large (medium) [I].** Every views, ast, catalog and binder test that parses SQL becomes an integration test or builds its parts (10-…md:22), and all ANSI grammar tests move to `chronicle-dialects/tests/` (12-…md:22). Parser tests alone are 3,761 lines (chronicle-parser/src/tests.rs). *Recommendation:* add a small `test-support` helper so tests below authoring can build a minimal `Syntax` + `NameRules` in one call. This avoids hundreds of edits to test setup.

## 5. How the code fits together

**Strengths**

- **The dependency graph is acyclic and matches design.md:84-122 [V].** I checked every `Cargo.toml` `[dependencies]` against the diagram:
  - lexer and syntax have no Chronicle dependencies;
  - the parser depends on dialect, lexer, syntax and diagnostics;
  - views depend on dialect, syntax and types;
  - the facade depends on authoring, ast, catalog, binder and dialects.
- **The data structures are well chosen.**
  - Rowan CST with half-open UTF-8 spans (D72).
  - An owned AST whose equality ignores spans, which is tested (chronicle-ast/src/lib.rs, `loc_never_affects_equality`).
  - Branded ids: `Model::key` returns `Result<&ObjectKey, ForeignId>` for an id from another model (chronicle-binder/src/lib.rs:8-9).
  - `ObjectKey` for identity across runs (D79).
- **The new hook design is sound [V].**
  - `Reported` can be built only by `ParserApi` (chronicle-dialect/src/hook.rs:105-109).
  - `wrap` closes what it opens on both success and failure (hook.rs:232-241).
  - A no-progress hook is turned into `HookMadeNoProgress` (chronicle-parser/src/grammar/engine.rs:196-214).
  - Kinds are allocated by `TypeId`, with no strings (syntax.rs `allocate_hook_kinds`).
  - Build-time checks cover undeclared words, duplicate types, and clashes with forms or query starts (syntax.rs `add_hooks`, `check_dispatch`).
  - All of these guarantees have named tests (chronicle-parser/src/hook_tests.rs:159-304; chronicle-dialect/src/hook_tests.rs:40-182).

**Weaknesses**

- **Two grammar mechanisms coexist (medium; transitional) [V].** The `Rule` interpreter (chronicle-dialect/src/spec.rs, 1,413 lines; dialect.rs, 1,641 lines) and the hooks both feed `statement_at` (engine.rs `StatementStart::{Form, Hook}`). That is fine during M20, but it doubles the mental model for anyone reading now. *Recommendation:* keep the window short, so that M20-03 follows 12 directly.
- **The binder takes the catalog and the whole `Dialect` [V].** It is `bind(statements, &dyn Catalog, &Dialect)` (chronicle-binder/src/bind.rs:18). This is acknowledged in roadmap.md:25 and the crate map (design.md:40); it is listed for completeness. Low severity because it is planned.
- **Hook path details (low) [V]:**
  - `ParserApi::node::<H>()` silently returns `SyntaxKind::Error` for an unregistered type (hook.rs:226-228). A hook that builds a node for a type its dialect did not register produces an `Error` node with no diagnostic. *Recommendation:* return a `Reported` error, or debug-assert.
  - Errors a hook records and then recovers from are discarded: only the failing `ErrorId` is surfaced, and the `Ok` path drops `errors` (engine.rs:207-212). *Recommendation:* emit every recorded error, or document that `expected` is only for failing.
  - Hooks bypass the parser's depth counter. There is no depth accounting in the hook path (engine.rs), while `MAX_DEPTH` guards the core grammar (parser.rs:42-68). This is harmless for top-level statement hooks today, but once M20-11 adds recursive places, a hook that recurses in its own code could overflow the stack. *Recommendation:* count depth in `wrap`.
  - Hook kind numbering uses `saturating_add`/`unwrap_or(u16::MAX)` (syntax.rs `allocate_hook_kinds`), so a kind overflow would collide silently instead of failing `build()`. This is theoretical.

## 6. Ease of use

**Library users**

- *Good:*
  - One facade crate (`chronicle`), and `parse(source, &dialect)` returns a `Parse` with errors as values.
  - The AST does not include spans in equality.
  - The doc example compiles (chronicle/src/lib.rs:6-39) [V].
- *Weak:* the AST cannot yet answer "which columns does this query read", which is the first question most tool authors ask. Until M20-06 and M22, sqlparser-rs is more useful for library users [V for the AST, I for the comparison].

**Dialect authors**

- *Good:* the SQLite example is small and readable. The `PRAGMA` hook is about 40 lines with exact error expectations (chronicle-dialects/src/sqlite.rs:72-117). A bad dialect fails at `build()` with a typed `DialectError`.
- *Weak (medium) [V]:*
  - The facade's headline doc example teaches the **deprecated** string-linked API: `name!("stage")`, `spec::seq`, `ClauseSpec` (chronicle/src/lib.rs:15-35). This is exactly what D73 removes.
  - The word `PRAGMA` is spelled three times as strings in sqlite.rs (`.reserve` at :40, `first_words` at :80, `expect` at :85), and a separate `.reserve` is required for the hook's first word to be "declared".
  - *Recommendation:* rewrite the facade example as a hook once M20-11 lands. Let `.statement(H)` declare `H::first_words()` itself, or offer a `const` word pattern.
- *Unclear:* the "custom binary" route (D74, design.md:265-274) needs `chronicle_cli::run(registry)`, which does not exist yet: `run()` takes no arguments (chronicle-cli/src/lib.rs:63-65) [V]. This is planned in M20-04.

**CLI users**

- *Good:* the diagnostics are genuinely rustc-quality, with spans, notes, help and suggested edits, plus `--short` [V, run above].
- *Weak (low) [V]:*
  - Modes are mutually exclusive flags (`--compile`, `--check`, `--query`, `--project`) rather than subcommands (chronicle-cli/src/lib.rs:35-58).
  - The about text still says "Parse SQL and print its concrete syntax tree" (:32).
  - `--project` guesses whether its argument is a path or SQL ("a value with whitespace that is not an existing path", :51-53), which is ambiguous for paths with spaces.
  - *Recommendation:* move to subcommands (`chronicle check`, `chronicle parse`, `chronicle tree`) before M21 adds `--env`, and make inline SQL explicit (`--sql`).

## 7. Clear, clean code

**Strengths [V]**

- Docs on public items are consistent and good, with module docs that include runnable examples (hook.rs:1-51).
- Names are careful and descriptive. Test names read as specifications (`a_failed_wrap_closes_its_node_so_what_follows_belongs_to_the_outer_one`).
- Clippy is clean under `deny(all)`.
- Code is table-driven where it can be.

**Weaknesses**

- Several files are large: `chronicle-dialect/src/dialect.rs` 1,641 lines, `spec.rs` 1,413 and parser `tests.rs` 3,761 [V]. Much of this goes away with the interpreter (M20-03).
- There is one `unreachable!` on a state the type admits (`RawKind::Candidate`, chronicle-lexer/src/lib.rs:715). Conventions R14 (conventions.md:74) says to split such a type. Low.
- Built-in dialects panic via `unreachable!` if their own build fails (sqlite.rs:68-69). That is acceptable as a bug-only invariant, but a test that builds every registry dialect would turn it into a test failure rather than a runtime panic. The conformance tests likely cover this already [I]. Low.

## 8. Reliability, now and along the roadmap

**Now: good for what exists [V]**

- 479 tests pass, including exhaustive invariant sweeps over generated inputs: lossless, ordered spans and progress, about 40k inputs at depth 3 and every built-in dialect (chronicle/tests/invariants.rs:1-7).
- There is a nesting limit and a sqlparser-rs ratchet that fails in both directions (benchmark README).
- Errors are values, and panics are confined.

**Gaps**

- **No coverage-guided fuzzing or long random inputs (medium) [V].** The generator enumerates concatenations of at most 3 to 4 atoms (invariants.rs:3-7), and there is no `cargo-fuzz` or proptest dependency (I grepped every Cargo.toml). Parsers and recovery code are where fuzzers find hangs and panics. This matters more once third-party hooks run inside the engine. *Recommendation:* ask for approval of `cargo-fuzz` (dev-only, outside Bazel) or a seeded random generator with longer inputs, run over every built-in dialect.
- **Correctness of binding depends on the dialect being right (high along the roadmap) [I].**
  - Chronicle's promise is "never wrong, say unknown" (D10.32).
  - With Postgres at about 10% upstream acceptance, many real files will be `Error`/`NotChecked`. That is honest, but if the share stays high the tool reads as noise.
  - A wrong grammar acceptance is worse: today `::` and `$` names are accepted in ANSI (roadmap.md:134). That produces false "known" facts.
  - *Recommendation:* add differential testing against a real engine parser early. libpg_query (the real Postgres parser) or a Postgres container fits D86's "optional oracles" and catches over-acceptance as well as under-acceptance.
- **Privacy rule R10 vs snippets (low/medium) [V].** R10 says diagnostics never show literal contents (conventions.md:70). The rendered snippet, however, prints the source line verbatim, literals included (my `--check` run showed `-'a'`). That is fine for local terminal output. It becomes a leak once M25 writes `markdown` PR summaries or `parquet`/`json`, which may be uploaded. *Recommendation:* state in D59 whether snippets are allowed per format, and mask literal tokens in snippets for non-terminal formats.

## 9. Use cases

Strong fits, if delivered:

1. **CI gate for SQL repositories and dbt builds:** unknown tables and columns, type errors, with a baseline and ratchet (D53, D10.26-27). This is the clearest near-term value.
2. **Migration checking with schema-at-step replay** (D54-D57, D88): "`orders.amount` dropped in `V7`". Few tools do this across Flyway, golang-migrate and dbmate.
3. **A lossless CST for formatters and linters** in Rust: sqlparser-rs cannot serve this, because it drops comments and whitespace.
4. **A substrate for custom dialects and engines** (D14 planner on top, design.md:602-612).

Weaker or crowded:

- Drift detection and environment comparison (M29) competes with Atlas, Liquibase diff, and Snowflake/BigQuery native tooling.
- Statistics-based rules need connectors and credentials, which works against "CI works offline" (D32).
- Lineage is table stakes in SQLMesh and dbt Fusion; Chronicle's edge would have to be certainty labelling, not lineage itself [I].

## 10. Ecosystem and comparison

The comparisons below are from public knowledge of the other projects, not verified in this repo [I].

| | Chronicle (planned) | sqlparser-rs | sqlglot | DataFusion | dbt Fusion | SQLMesh |
|---|---|---|---|---|---|---|
| Language | Rust | Rust | Python (Rust tokenizer opt.) | Rust | Rust | Python (on sqlglot) |
| Lossless CST | yes (today) | no | no | no (uses sqlparser-rs) | no (ANTLR) | no |
| Dialects | 4 thin today | ~20 broad | ~30 broad, transpiles | via sqlparser-rs | per-warehouse full grammars | via sqlglot |
| Binding/types | planned M22-M23 | none | optimizer qualifies columns, annotates types | full planner | yes, static analysis | via sqlglot |
| Certainty model | core idea (D10) | — | — | — | — | — |
| Catalog/env/drift | planned M24-M29 | — | schema dict | catalog API | warehouse metadata | environments, plans |
| Migrations | planned M27 | — | — | — | — | own plan/apply |
| LSP | planned M30 | — | — | — | yes | partial |

Who would build on Chronicle:

- authors of Rust SQL formatters and linters, who need the lossless CST;
- engine authors who want a front end with binding but without a planner, the DataFusion-style pattern (D14);
- data-platform teams who want an offline, certainty-labelled CI gate.

Where Chronicle differs:

- a lossless CST plus an owned AST plus a semantic model in one stack;
- certainty as a first-class API (`Certain<T>`, D10.19);
- typed, build-validated dialect hooks;
- environments and migrations as first-class inputs.

Where competitors are far ahead:

- breadth of dialects (sqlglot, sqlparser-rs);
- a working type checker and lineage (sqlglot's optimizer, dbt Fusion);
- adoption and integrations.

Chronicle should **not** try to win on dialect breadth or transpilation. It should win on *"the checker that never lies and tells you why it doesn't know"* plus lossless tooling. design.md:622-636 already frames "take/leave" against sqlparser-rs, DataFusion and dbt Fusion well. It does not mention **sqlglot or SQLMesh**, the closest competitors in breadth and lineage, nor SQLFluff (lossless lint/format) or Squawk/Atlas (migrations). *Recommendation:* add those rows so the positioning is checked against the real field.

---

## Top 5 strengths

1. **A distinctive, well-specified certainty model** (D10): unknown is not wrong, typed reasons, propagation and root causes. This is a real differentiator.
2. **Engineering discipline that holds in the code** [V]:
   - error-type rules R1 to R16 are followed;
   - panics are confined, and clippy is clean under deny-all;
   - 479 tests pass, including invariant sweeps;
   - Cargo and Bazel are kept in step.
3. **A sound typed-hook design** for dialect grammar [V]. Guarantees are enforced by construction (`Reported`, `wrap`, the progress check) and tested; it is better than sqlparser-rs's `supports_*` flags.
4. **A lossless CST and excellent rustc-style diagnostics already working** [V].
5. **An honest, cross-referenced documentation system** [V]: one decision record, one crate map, and a roadmap that lists where code and decisions differ.

## Top 5 risks

1. **(High) Scope against capacity.** Eleven milestones that each amount to a product. Decisions run far ahead of code, and the plans churn (D73 → D90, M6/M7 → M20, ParserExtension built then deleted). *Mitigation:* pick one beachhead (the M22 dbt CI gate) and keep M24 and later at direction level.
2. **(High) M20 is overloaded and does not deliver user value directly.** 12 tickets, a crate split and a full Postgres corpus before binding work begins. *Mitigation:* split into an architecture milestone and a Postgres AST milestone, each with a measured exit.
3. **(High) Dialect fidelity.** About 10% upstream acceptance for Postgres and Snowflake, and ANSI over-acceptance (`::`, `$`). The binder's correctness promise depends on the grammar being right. *Mitigation:* use a differential oracle (libpg_query or a live engine) and track acceptance on the roadmap.
4. **(Medium) Layering ambiguity in D90.** It is unclear where binder and catalog sit relative to authoring when they must read declarations authoring defines (design.md:124 vs :199; ticket 10:22). *Mitigation:* settle it in the crate map before M20-07/M22.
5. **(Medium) Closed binding options against "dialects without a release".** *Mitigation:* survey the target engines' name-resolution rules up front, and state the limit in README aim 5.

## Overall verdict

Chronicle is a **well-engineered, well-documented, early-stage foundation with an ambitious and somewhat over-specified plan**. What exists, the lexer, lossless parser, diagnostics, dialect builder and the new typed hooks, is high quality and verified: tests and clippy are green, the invariants are tested, and the design is principled. The M20-02 hook work is a solid tracer. The D90 grooming correctly diagnosed a real layering flaw, though it left the binder/authoring boundary ambiguous.

The main risk is not code quality but **time to first real value**. The user-facing promise (project-wide, certainty-labelled checking) begins at M22, behind a heavy M20. Parse coverage of real dialects is still around 10%, and the plan's later breadth (catalog, connectors, inspection, migrations, LSP, multi-engine) competes with mature tools. If the team narrows to one beachhead and measures dialect fidelity against a real engine, Chronicle has a credible and differentiated niche: the honest SQL checker with a lossless tree. Without that focus, it risks staying a beautifully specified front end that few people can use yet.

**Rating:**

- Architecture and code quality: strong.
- Docs and process: strong, but heavy.
- Current capability: early.
- Roadmap realism: medium-low without re-scoping.
