# Chronicle: the advocate's report

Paths are relative to `/Users/abuadan/Github/monorepo/`. **[V]** means I checked it (ran it, or read the code). **[I]** means I inferred it from documents or design and did not see it in running code. **[P]** means it is planned and not built.

## What I ran (read-only)

- `cargo test --locked -p chronicle -p chronicle-*` (all 17 crates, run from `rust/`): **479 passed, 0 failed, 0 ignored, in 42 result suites** **[V]**. conventions.md:39 says 477 tests in 40 binaries; the difference is the new, uncommitted `hook_tests.rs` files, so that count is two tests and two binaries out of date.
- `cargo clippy --locked --all-targets` on the same crates: **0 warnings or errors** **[V]**. The workspace denies all warnings and all of `clippy::all` (rust/Cargo.toml:167-174).
- I ran the `chronicle` CLI on hand-written inputs: unknown tables, a broken `PRAGMA`, an unclosed paren, 5,000 levels of nested parens, and literals that look sensitive. The results are in sections 6 and 8.
- I did not run `bazel test` or `cargo doc`.

---

## 1. Chronicle as a whole

**What exists today:** about 26k lines of Rust in 17 crates (`find … | wc -l` per crate) **[V]**:

- a lossless CST parser for four built-in dialects;
- an owned AST;
- a first binder and catalog, which resolve tables and suggest "did you mean" fixes;
- one diagnostic model;
- a CLI;
- a conformance harness;
- a corpus ratchet.

The README describes the state honestly ("The parser half is complete, and name checking has started", README.md:30-32) **[V]**.

The main strength is that the project knows what it is and keeps a disciplined record of it:

- **Decisions are numbered.** D1 to D90 are each stated as currently true, with *Replaces* lines (decisions.md:1-3; D90 at :50-57).
- **Crate ownership is in one table.** Each crate has Aim, Owns, Must not and Status columns (design.md:23-53).
- **Milestones say what a user gets.** Each roadmap row says what "a user can then" do (roadmap.md, Milestones table).

Few projects of this size have documents this consistent.

## 2. Aims

- **"Unknown is not wrong" is a sharp aim that sets Chronicle apart** (README.md:9; D10 at decisions.md:74-84). Linters get abandoned because of false positives. Chronicle aims to say *unknown, with a reason and a fix*, not to emit an error. It already does this in a small way: the binder's `Resolution` enum (chronicle-binder/src/model.rs:63-74) separates `NotFound` ("the catalog is complete and has no such relation") from `Unknown(UnknownReason)` ("this is not an error") **[V]**. The full `Certain<T>` model, with typed reasons and propagation, is **[P]**: grep finds no `Certain<` in the code.
- **The scope is bounded.** Chronicle has no planner or optimiser (D14), never writes to a database (D65), and has a "which core aim needs this?" test for new work (D22; conventions.md "Working rules"). These lines keep the project from becoming a second sqlglot or DataFusion.
- **Privacy is a design rule (R10, R16).** Diagnostics never quote literal contents. I checked this **[V]** by running `SELECT 'secret-ssn-123' FROM WHERE;`. The error messages say "expected a table reference, found keyword `WHERE`" and do not name the literal. The source line does appear in the code snippet, as it does in rustc. There is a test called `literal_contents_never_appear_in_errors`. Few SQL tools treat customer data in SQL as sensitive by construction.

## 3. Roadmap

- **Each milestone ends in something a user can run.** For example, M21: "run `chronicle --env dev` against a `chronicle.toml`…", and M22: "see every unknown table, column, CTE and `*` input across a project" (roadmap.md, Milestones table). Each milestone also has a concrete "Done when", such as M22's "a dbt `target/run/` project reports every unknown name with a fix and one root cause per cascade" **[V]** (read).
- **The order follows dependencies.** The order is base, project description, binding, types, catalog, outputs, then rule families on top, and each section says "Needs M2x". Users get value early: whole-project unknown-name checks arrive in M22, before types, lint or LSP.
- **The gap between code and decisions is tabulated.** "Where the code differs from the decisions" (roadmap.md) lists each mismatch and the milestone that fixes it. One example is today's default `public` schema, which D50 forbids and M21 removes. The CLI even warns about it in its own output (README.md:52, and my CLI run). **[V]**
- **Open questions are scoped and dated against milestones.** Q1 (a dump as migration baseline) must be settled before M27. Q2 (the ANSI lexical reference) must be settled before M20 ends.

## 4. How the roadmap will be built

- **There is a ticket for every step.** `.scratch/chronicle-m20-base/issues/` has 12 tickets and `chronicle-m22-binding/issues/` has 13 **[V]**. Each has `Blocked by`, Goal, Slice, Touches, Done when, Out of scope and Docs sections. An example is M20-10 (`.scratch/chronicle-m20-base/issues/10-dialect-layer-split.md`). Its done-when items can be checked mechanically: "`cargo tree -e normal -p chronicle-views` lists no `chronicle-parser`", and "`chronicle-dialect`, `HookEngine`, `hook::run` and `ErrorId` no longer exist".
- **Big refactors are planned in safe steps.** M20-10 says: "do it in steps that each leave every test passing (language data out first, then the hook API into the parser, then the assembly in authoring)" **[V]** (read).
- **Grooming feeds back into decisions.** Ticket 09 produced D90. D90 records what it replaced ("*Replaces:* D73's single `Dialect` at the bottom of the stack… with `HookEngine` inverting the parser's dependency", decisions.md:57). So the team noticed that the M20-02 work had exposed `HookEngine`/`ErrorId` as public API (hook.rs:111-147), and it scheduled the fix instead of letting the layering decay. **[V]**
- **"Delete as you go" (R14) and "tests first" are written rules** (conventions.md). The M20-02 tests document a migration: sqlite.rs:171 notes that the node name changed from the rule's `Pragma` to `PragmaStatement` **[V]**.

## 5. How the code fits together

- **The pipeline is staged, with one owner per structure:** text, lex, tokens, parse, CST, lower, owned AST, bind, semantic model (README.md "How it works"; design.md:57-84). Today the crates match the map's "exists" rows (design.md:29-50) **[V]** (crate list in `rust/crates`).
- **The typed `SyntaxHook` design is clean (M20-02, uncommitted)** (chronicle-dialect/src/hook.rs) **[V]**:
  - A hook is a type, and nothing links it by a string name. `p.node::<Self>()` gets the node kind allocated for that type (hook.rs:226-228).
  - `ParserApi::wrap` always closes the node it opens, even on failure (hook.rs:231-241). This makes balanced events a property of the API, not something each hook must remember.
  - `Reported` can only be constructed by `ParserApi` and is `#[must_use]` (hook.rs:105-109). A hook therefore cannot fail without recording an `Expectation`, so every hook error has an exact span.
  - The engine catches a hook that makes no progress (hook.rs:14-15). The test `a_hook_that_accepted_its_first_words_and_consumed_nothing_is_an_error_and_the_parse_moves_on` (chronicle-parser/src/hook_tests.rs:197) checks this.
  - Further tests check balance (:214), zero-width missing-token spans (:253), recovery on a hook's first words (:292), and hooks being scoped to the dialect that registers them (:304).
- **SQLite `PRAGMA` is an end-to-end proof of the hook design** (chronicle-dialects/src/sqlite.rs:76-114). It is about 40 readable lines with no string links, and its error is precise. I ran `PRAGMA journal_mode = ;` and got "expected a literal or a word" at 1:23, with the parse moving on to the next statement **[V]**.
- **D90 places each dialect part in the layer that reads it** (decisions.md:50-57). Each layer receives only its own part: `parse(source, &syntax)`, `lower(&parse, &lowering, &name_rules)`, and the binder gets `&NameRules`/`&BindingOptions`. That is the dependency-inversion fix a reviewer would ask for, and it was found and recorded before anyone asked. **[P]**: M20-10 to M20-12.

## 6. Ease of use

- **Diagnostics are in the style of rustc and already good** **[V]**, from running the CLI:

  ```
  error[chronicle::bind::unknown_table]: no table named `ordrs`
   --> <project>:1:15
  1 | SELECT * FROM ordrs; CREATE TABLE orders(a int);
    |               ^^^^^ not in the catalog
    = help: did you mean `orders`?
      SELECT * FROM orders; CREATE TABLE orders(a int);
  ```

  An unclosed paren gets two labels, one on the opener ("this `(` is not closed") and one where `)` was expected, plus a fix that can be applied. A `--short` mode prints one line per diagnostic for CI or grep. Codes are stable (`chronicle::parse::unexpected_token`).
- **Defining a dialect is a builder call.** The facade's doc example (chronicle/src/lib.rs:9-41) adds a `QUALIFY` clause, an `@stage` table source and a `|>` operator level in about 25 lines, and runs as a doc test **[V]**. That example uses the `ClauseSpec`/`spec::` interpreter, which M20-03 removes; the hook form in sqlite.rs is the future form.
- **The conformance harness is easy to use.** It takes fixture files with `--! ok` / `--! error CODE` markers and holds every case to the invariants (chronicle-dialect-testing/src/lib.rs:1-21) **[V]**.
- **Limits:** the CLI is flag-based (`--check`, `--project`) and has no `chronicle.toml` yet **[P, M21]**. `--project` takes only one file.

## 7. Clear, clean code

- The rules are written down (conventions.md R1-R16) and followed in the code I sampled **[V]**:
  - per-layer error enums (`BindErrorKind`, `ParseErrorKind`);
  - R4's lint attribute `#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]` in all 10 core library `lib.rs` files (chronicle, ast, authoring, binder, catalog, dialect, lexer, parser, source, syntax);
  - no `unsafe` in any chronicle crate (grep);
  - zero clippy warnings under `deny` across the workspace.
- **The tests read as specifications**, for example `nesting_past_the_limit_is_a_typed_error_not_a_stack_overflow`, `each_lexical_error_is_reported_exactly_once`, `error_types_are_send_sync_and_static` and `one_error_does_not_hide_the_statements_around_it` (seen in the test output) **[V]**.
- **Docs are a first-class product.** Every public hook item has a `///` comment explaining *why* (hook.rs:1-26 states the engine's four guarantees), and there are runnable doc examples (hook.rs:27-51; sqlite.rs:16-20).

## 8. Reliability now and along the roadmap

- **Generated invariant tests run on every built-in dialect** (chronicle/tests/invariants.rs) **[V]**. The generator has no dependencies; it builds every concatenation of up to 3 atoms (about 40k inputs; depth 4 gives about 1.3M) from awkward pieces: quotes, `$a$`, comment openers, `é`, `日`, NBSP and `::`. The tests assert that:
  - the lexer is lossless, gap-free and makes progress (:70-90);
  - the parse is lossless and never panics (:92-105);
  - error spans are in bounds and token-aligned (:107ff).
  All pass.
- **Stays up on hostile input** **[V]**:
  - 5,000 nested parens gave a typed `chronicle::parse::nesting_too_deep` error (limit 256, chronicle-parser/src/parser.rs:42), not a stack overflow. 128 duplicate follow-on errors came with it, which the critic may fairly cite.
  - Oversized sources give an empty root and one error instead of a panic (test `oversized_source_yields_an_empty_root_and_one_error_instead_of_panicking`).
- **A ratchet guards against regressions.** The sqlparser-rs upstream corpus (615 cases across five dialects) has an `accepted.txt` of 63 accepted IDs. A test fails if that set changes in either direction (chronicle-benchmark/src/lib.rs:108-119; D86) **[V]**. Honest note: 63/615 is low coverage, which the roadmap's "Corpus acceptance counts are stale" gap acknowledges. The *mechanism* protects the parser as the roadmap proceeds.
- **Typing guards against errors along the roadmap.** Exhaustive public enums make a new variant a compile error at every match (R13). Hook guarantees are enforced by the API's types rather than by convention (section 5). Cargo and Bazel are kept in step with the same lint config (D83).
- **The claims discipline holds.** Analysis not done yet is reported, not faked. `not_checked.rs` turns unanalysed parts into note-level diagnostics, never errors (chronicle-binder/src/not_checked.rs:8-11), and the CLI counts them ("0 part(s) not checked") **[V]**. Minor flaw: those notes cite archived milestone numbers ("planned in M7-04", :17-24) that are stale under the M20-M31 plan.

## 9. Use cases

From README.md:7-24, ranked by how built they are:

1. **Built:** syntax checking of SQL files in four dialects, with rustc-quality diagnostics (`--check`), and a lossless CST for formatter and editor authors **[V]**.
2. **Built:** "unknown table, did you mean" within a file **[V]**.
3. **Built, near-term:** cheap custom dialects (sqlite.rs is "the worked example… copy it to start your own", :1-4) **[V]**.
4. **Planned, high value:** cross-file project checking in any order (the README's `orders.sql`/`revenue.sql` example). This is the core pitch for analytics engineers **[P, M22]**.
5. **Planned:** migration-sequence checking ("created in V1, dropped in V7") **[P, M27]**, drift versus pending **[P, M29]**, and an LSP **[P, M30]**.

## 10. The possible ecosystem

Where Chronicle sits apart (everything below is design-level **[I/P]** unless marked):

| Versus | What Chronicle offers that it doesn't |
|---|---|
| **sqlparser-rs** | Lossless CST: comments and whitespace are kept, so exact autofix and formatting are possible **[V]**. Error recovery across statements **[V]**. Binding and catalog layers **[partly V]**. Dialects added without forking: per-dialect modules or crates instead of one union AST with `supports_*` flags (design.md:622-632, which also lists what Chronicle takes from it). |
| **sqlglot** | Rust speed and an embeddable library; a typed certainty model, where sqlglot's optimiser and qualifier guess or raise **[P]**; diagnostics with spans and fixes **[V]**; a privacy rule for literals **[V]**. Chronicle deliberately does no transpiling or optimising (D14). |
| **DataFusion** | Not a competitor. Chronicle is a front end whose public semantic model is meant to host a third-party planner (design.md:602-612; D14). It could be a DataFusion-like engine's front end for any dialect **[P]**. |
| **dbt-fusion** | Lossless and extensible handwritten hooks instead of generated ANTLR grammars per warehouse (design.md:634). Open dialect authoring. Migrations, drift and environment comparison outside dbt. It reads dbt's `target/run/` output, so it works alongside dbt rather than replacing it (D58) **[P]**. |
| **SQLMesh** | Not built on sqlglot's guessing. Explicit `Complete`/`AtLeast` source sets, so "not found" and "not known" stay separate (D10(6-7)) **[P]**. Checks migration tools (Flyway, golang-migrate, dbmate) instead of owning state (D57) **[P]**. |

The ecosystem idea is a public core with crates on top that use only public API ("no back doors", D22 and D35; crate map categories). If this is enforced, as M20-10's `cargo tree` done-when suggests it will be, third parties can build linters, catalogs and planners on equal terms with Chronicle's own tools.

---

## The 7 strongest points, ranked by how much they matter to users

1. **Diagnostics a user can act on, working today.** They follow rustc's format, with exact spans, labels on both opener and expected closer, stable codes, "did you mean" fixes that can be applied, and `--short` for CI. Evidence: CLI runs (sections 6 and 8); the binder's `Resolution` enum (chronicle-binder/src/model.rs:63-74); span rules in R8. **[V]**
2. **A correct, crash-resistant parser, proven by generated invariants.** It is lossless, keeps exact byte spans, recovers across statements and gives a typed nesting limit. Tests sweep about 40k generated inputs on every dialect (chronicle/tests/invariants.rs:70-120), 479 tests pass, and clippy is clean under deny. **[V]**
3. **"Unknown is not wrong" (D10).** Few SQL tools aim for this, and it is what keeps a checker from being switched off for false positives. Its seed exists (`Resolution::NotFound` vs `Unknown`, `not_checked.rs` notes that are never errors). The full model is **[P]** (M22).
4. **The typed hook API makes dialects cheap and safe (M20-02).** Hooks have no string links. `wrap` keeps events balanced, `Reported` forces every failure to carry a span, and the engine catches hooks that make no progress. SQLite `PRAGMA` takes about 40 lines (hook.rs:105-241; sqlite.rs:76-114; parser hook_tests.rs:159-304). **[V]**
5. **A clear architecture and the discipline to keep it clear.** There is one crate map with "Must not" columns. D90 found and scheduled a fix for the layering leak that M20-02 introduced (`HookEngine` public). Done-whens can be checked mechanically (M20-10). Code and decision gaps are tabulated on the roadmap. **[V]** for the documents; **[P]** for the split itself.
6. **Privacy by construction (R10, R16, D15).** Literal contents never reach error messages (verified by CLI and by the test `literal_contents_never_appear_in_errors`). Statistics are aggregates only. It never writes to a database. This matters for regulated data teams. **[V]** for R10 in errors; the rest **[P]**.
7. **A roadmap that delivers value in order.** Every milestone ends in a user-runnable result with a concrete done-when. Tickets exist through M22. Project-wide unknown-name checking (M22) comes before types, lint and LSP, which is the right order for the analytics-engineer user. **[V]** (documents)

### Honest caveats the judge should weigh against the above

- Semantic analysis is thin today: tables only, within one file. Columns, CTEs, types, project mode, lineage, migrations and LSP are all planned.
- Upstream corpus acceptance is 63/615. The Postgres dialect is described as "minimal".
- There is some drift in the documents: test counts (477 vs 479), the "planned in M7-04" strings, and the facade doc example using the interpreter that is being deleted.
