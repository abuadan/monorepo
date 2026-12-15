# Chronicle review panel: the judge's verdict

All paths are relative to `/Users/abuadan/Github/monorepo/`. I worked read-only. I re-ran these myself:

- `cargo test --locked -p chronicle -p 'chronicle-*'`: **479 passed, 0 failed, 42 result lines**.
- `cargo build --locked -p chronicle-cli`. The `dev` profile here is "optimized + debuginfo", so "debug" and "release" are closer than the critic implies.
- `target/debug/chronicle` on hand-written SQL in `scratchpad/judge/`.

The reports are referred to as **R** (reviewer), **A** (advocate) and **C** (critic).

## 1. Rulings

| # | Finding | Source | Ruling | Final severity | Evidence |
|---|---|---|---|---|---|
| 1 | "The parser half is complete" overclaims | R (medium), C 1.1 (critical) | UPHELD-ADJUSTED | **High** | README.md:27 says "complete". `accepted.txt` lists 62 accepted cases: postgres 20, snowflake 29, hive 6, databricks 5, bigquery 2. That is out of 615 (`chronicle-benchmark/corpus/upstream/*.jsonl`). I re-ran all 11 of C's everyday Postgres statements: all 11 exit 1 with `--dialect postgres`, while `SELECT a::int` passes under `--dialect ansi`. It is not critical: roadmap.md:10 says "a minimal Postgres", and "parse any Postgres file" (roadmap.md:36) is M20's *target*, not a claim. A's verdict that README "describes the state honestly" is REJECTED. |
| 2 | The CLI says "0 part(s) not checked" for a query whose select list and WHERE are dropped | C 7.1 (critical); A cites the counter as a strength | UPHELD-ADJUSTED | **High** | Reproduced: `--project "CREATE TABLE t (a int); SELECT nonexistent, f(q) FROM t WHERE zzz = 1 GROUP BY y ORDER BY w"` prints `checked 1 file(s): 0 error(s), 0 part(s) not checked` and exits 0. `Select` holds only `from` and `not_checked` (chronicle-ast/src/lib.rs:238-247). This breaks D2 "Nothing is dropped" (decisions.md:41), R15 (conventions.md:67) and "Claims match the code" (conventions.md:14). The divergence table (roadmap.md:18-28) lists only `WITH`. Rated High, not Critical, because nothing is released and nobody relies on it yet. It is still the one place where the code contradicts the project's central promise. |
| 3 | A long `1 + 1 + …` aborts with a stack overflow | C 8.1 (high) | UPHELD-ADJUSTED | **Medium now, High before M30** | Reproduced: `--check` passes at 50k terms and aborts at 100k (exit 134, "has overflowed its stack"). `--compile` already aborts at **50k**. `--project` passes at 50k. Deep prefix chains (`-` × 100k) and 5,000 nested parens are caught by the nesting limit (chronicle-parser/src/parser.rs:42). Only left-deep binary trees escape it. Inputs of 50k or more terms are rare today. It is an abort, though, so it will matter for an LSP. |
| 4 | "A broken hook cannot stall the parse" overclaims; a hook can hang | C 8.3 (medium) | UPHELD | **Medium** | Progress is checked only after the hook returns (chronicle-parser/src/grammar/engine.rs:199-211). It is worse than C says: `bump` does nothing at end of input (chronicle-dialect/src/hook.rs:130-134), so an ordinary hook loop such as `while !p.at(&RParen) { p.bump() }` spins forever on an unterminated input. Nothing can stop an arbitrary `loop {}`, but a step budget on `at`/`bump`, like rust-analyzer's parser fuel, would catch this common bug. The doc line at hook.rs:14-15 should be narrowed. |
| 5 | Unknown `ErrorId` mislabelled as `HookMadeNoProgress` | C 8.3 | UPHELD | Low | engine.rs:208-210 documents this choice. The type is deleted in M20-10 (`.scratch/chronicle-m20-base/issues/10-dialect-layer-split.md:18`). |
| 6 | `HookSlot` equality uses `Arc::ptr_eq` | C 8.3 | REJECTED as a defect | n/a | It is deliberate and documented: "the same registration" (hook.rs:326-330). Dialects are compared by identity on purpose. |
| 7 | D90 is ambiguous about whether binder and catalog depend on authoring | R (medium) | UPHELD | **Medium** | Declarations live in authoring and are "read by binder, type checker, catalog" (design.md:199; decisions.md:54 "a layer above reads"). The grooming notes put the binder and catalog "above authoring" (`.scratch/chronicle-m20-base/issues/09-groom-dialect-layer-split.md:26`, :157, :296). But ticket 10 calls their tests "tests below authoring" (10-…md:22). design.md:124 has them depend only on `chronicle-language` and does not list authoring. If the binder sits above authoring, it can name `Dialect`, and D21/D90's "the binder takes only `NameRules` and `BindingOptions`" is enforced only by the "Must not" column (design.md:38), not by Cargo. |
| 8 | `Expectation::Named(Box<str>)` against "no prose fallback" | C 7.3 (medium) | UPHELD-ADJUSTED | **Low-medium** | design.md:222 says "there is no prose fallback". `Named` exists (chronicle-dialect/src/expectation.rs:36-37). The engine builds it from strings at engine.rs:565, 685, 700 and 713, including "valid syntax for this construct". Because `Expectation` is public, a hook can call `p.expected(Expectation::Named(..))`. It is pre-existing: it was in `chronicle-parser/src/error.rs` at HEAD and moved here, not added by M20-02. So the doc sentence is false, but no hook in the repo uses `Named`. |
| 9 | New core variants `Number`/`LiteralOrWord` show that "cheap dialects" broke on the first hook | C 2.3 (high) | UPHELD-ADJUSTED | **Medium** | expectation.rs:32-35. The M20-02 Answer records the addition (02-syntax-hook-tracer.md:45). Both variants are generic, not specific to PRAGMA, so "a dialect construct leaking into core" overstates it. The real point stands: `Expectation` is closed, and `Terminal` has no "any word", so a third-party hook with a new expectation can choose only `Named` (prose) or a Chronicle release. |
| 10 | `#[non_exhaustive]` against R13 | C 7.3 (medium); A claims R13 holds | UPHELD-ADJUSTED | **Low** | R13 says public enums are exhaustive inside the workspace (conventions.md:63). There are **11** occurrences, not the 9 C listed: chronicle-dialect/src/expectation.rs:12; chronicle-parser/src/error.rs:86, :115; chronicle-dialect/src/spec.rs:435, 458, 473, 1010, 1025, 1035, 1069; chronicle-dialect/src/type_catalog.rs:30 (C missed this one). Most date from commit 76de45a, "non_exhaustive spec types", made before R13 was written. A's claim that "a new variant is a compile error at every match (R13)" is false for these types. |
| 11 | Unknown tables reported as errors contradict D10 and README.md:9 | C §9 | UPHELD-ADJUSTED | **Low-medium** | Partly covered by D10(6-7): under a `Complete` set, an absence is a known fact (decisions.md:76). But the CLI hard-codes `Completeness::Complete` for a single file (chronicle-cli/src/lib.rs:175), so nobody stated completeness. README.md:9 describes exactly this case ("a table defined nowhere it can see … never reports it as wrong"), and README.md:43-49 shows the error. This assumption is missing from the divergence table (roadmap.md:18-28), unlike the similar `public` default (:23). M22-09 fixes it (`.scratch/chronicle-m22-binding/issues/09-certainty-core.md:13`). |
| 12 | Docs-to-code ratio of about 3 words per line | C 4.4 (high) | UPHELD-ADJUSTED | **Medium** | My counts: 26,208 Markdown words in the crates; 45,711 in `.scratch/*chronicle*`, of which 20,101 are active M2x/M3x tickets; 26,314 Rust lines, of which 21,791 are not blank and not `//`. The ratio is about 3.3 including the archive and about 2.1 without it. Words and lines are not like units, so the ratio overstates the problem. Calling D44 the cause is C's inference. Churn is real; see #13. |
| 13 | Churn: the interpreter was built on 4 Dec and condemned by 13 Dec; plans renumbered | R (medium), C 4.1 (high) | UPHELD | **Medium** | `git log`: 581a9f8, 8bae02f and 086e97e (ParserExtension) are all dated 2026-12-04. D73 (decisions.md:48) and M20-03 delete them. D70 records the renumbering. This is a sign of deciding too early. It is not yet a cost in bugs. |
| 14 | M20-02 put the API against its own ticket and was superseded at once | C 4.2 (high) | UPHELD-ADJUSTED | **Low** | The ticket says `ParserApi` goes in `chronicle-parser` (02-…md:17); it is in fact in `chronicle-dialect` (hook.rs:24). The Answer records this openly (02-…md:47). A Cargo cycle forced the move, and D90 resolves it. It is a tracer working as intended, not a process failure. |
| 15 | Three parsing mechanisms coexist (R14) | R (two, medium), C 4.3 (three, medium) | UPHELD | Low-medium | `ParserExtension` survives alongside `Rule` and `SyntaxHook` until M20-03 (spec.md:29). It is acknowledged at roadmap.md:20. |
| 16 | M20 is overloaded; 4 of 12 tickets change no behaviour and are ordered before Postgres coverage | R (high), C 3.2 (high) | UPHELD | **High** | `.scratch/chronicle-m20-base/spec.md:29` gives the order "02 → 09 → 10 → 11 → 12 → 03", and 07 needs 03 and 10. Ticket 08 puts "making more cases parse" out of scope (08-…md). |
| 17 | M20's done-when can be met by choosing the corpus | C 3.4 (high) | UPHELD | **High** | The done-when is "the Postgres corpus lowers with no construct dropped" (spec.md:20). That corpus has 2 lines (corpus/postgres.jsonl), and 08 grows it "where 07 needs coverage". Missed by C: the done-when has **no parse-rate floor**, so statements that fail to parse (`Statement::Error`) count as "not dropped". |
| 18 | Scope against capacity | R (high), C 3.1 (critical) | UPHELD-ADJUSTED | **High** | There are 12 milestones (roadmap.md:34-47) and one human author: 93 commits by Abu Adan, 78 co-authored by Claude (`git log`). Capacity is an inference. "Critical" assumes a deadline the docs do not state. |
| 19 | Data engineers get no usable full dialect until M31 | C 3.3 (high) | UPHELD | **High** (strategic) | roadmap.md:47 and Q4 (:124-126) leave the second dialect open. M22's done-when is a dbt project (roadmap.md:59). That dbt users mostly run Snowflake, BigQuery or Databricks is a reasonable inference. |
| 20 | M22 likely needs M23 built-ins | C 3.5 (medium) | UNVERIFIABLE (plausible) | Medium weight | M22's sample `sum(amout)` (`.scratch/chronicle-m22-binding/spec.md:20`) needs `sum` to resolve. Built-in declarations are designed in M23 (D90, decisions.md:55). The M22 tickets say nothing about how functions resolve. |
| 21 | Aim 5 ("no release") conflicts with closed `BindingOptions` | R (medium) | UPHELD | Medium | "No code escape hatch" (decisions.md:54) against README.md:13. Together with #9, this applies to grammar errors as well as binding. |
| 22 | Aims spread across five products | R (high), C 2.1 (high) | UPHELD | High | README.md:9-15. D22 (decisions.md:26) is a scope brake, but it ranks nothing. |
| 23 | Two documents describe two products | C 2.2 (medium) | UPHELD-ADJUSTED | Low | `.scratch/chronicle-opportunities/research.md:3` is marked "Settled, kept as research", so README is the authority. |
| 24 | No sqlglot, SQLMesh, SQLFluff, Squawk or libpg_query in the positioning | R, C 10.1 (high) | UPHELD | Medium | grep over `rust/crates/chronicle/*.md` finds none. design.md:622-636 covers only sqlparser-rs, DataFusion and dbt Fusion. |
| 25 | Too many crates (17 for about 26k lines) | C 5.1 (medium) | UPHELD-ADJUSTED | Low | True, but splitting into crates is the project's way to enforce layering (D27, D90's `cargo tree` done-when). It is a matter of taste. |
| 26 | `chronicle-source` depends on the lexer | C 5.2 | UPHELD | Low | chronicle-source/src/lib.rs:21 imports `SourceText` from the lexer, while the crate map says source owns `SourceText` (design.md:29). Shown in the diagram (design.md:91). |
| 27 | Binder and catalog dev-depend on `chronicle-dialects` | C 5.2 | REJECTED as a current violation | n/a | D90 is not built yet (roadmap.md:21). Ticket 10 keeps exactly this dev-dependency for integration tests (10-…md:22). |
| 28 | Plan for `Symbol` contradicts itself | C 5.3 (low) | UPHELD | Low | design.md:33 puts `Symbol` in language. 10-…md:17 omits it. It is defined in chronicle-lexer/src/symbol.rs:11. |
| 29 | Core catalog planned to depend on `connect` | C 5.4 (medium) | UPHELD-ADJUSTED | Low | design.md:117 and :122. It is a side crate behind feature flags (design.md:52). Worth stating against D22, but it is not a defect today. |
| 30 | CLI bypasses the facade | C 5.5 (low) | UPHELD | Low | chronicle-cli/Cargo.toml. It is documented in the diagram (design.md:106). |
| 31 | `node::<H>()` silently returns `Error` | R, C 6.1 (medium) | UPHELD | Low-medium | hook.rs:224-228. This contradicts design.md:164's "build-time errors otherwise". |
| 32 | `PRAGMA` is spelled three times | R, C 6.1 | UPHELD | Low | sqlite.rs:40, :80, :85. |
| 33 | Errors a hook records and then recovers from are discarded | R (low) | UPHELD | Low | engine.rs:205-212. |
| 34 | Hooks bypass the depth counter | R (low) | UPHELD | Low (future) | There is no depth accounting in `run_hook`. It matters once M20-11 adds `p.expr()`. |
| 35 | `saturating_add` in hook kind allocation | R (low) | UPHELD | Low (theoretical) | chronicle-dialect/src/syntax.rs:510-513. |
| 36 | Facade doc example teaches the deprecated API | R (medium), A (noted) | UPHELD-ADJUSTED | Low-medium | chronicle/src/lib.rs:9-41 uses `name!`, `spec::seq` and `ClauseSpec`, all removed by D73. |
| 37 | CLI uses mode flags, has a stale about text, and guesses path or SQL | R, C 6.2 (low) | UPHELD | Low | chronicle-cli/src/lib.rs:30-58. `about` still says "print its concrete syntax tree". |
| 38 | Three rule-naming schemes | C 6.3 (medium) | UPHELD-ADJUSTED | Low | The code uses `chronicle::bind::unknown_table`. M22's spec uses `unknown-column` (`.scratch/chronicle-m22-binding/spec.md:13`, and `error[unknown-column]` at :17). README.md:94 uses `habits.select-star`. M22-12 settles kebab-case names (12-…md:13), so this is open but scheduled. |
| 39 | User-visible messages cite dead milestones (M7-04) | A (minor), C 7.2 (medium) | UPHELD | Low-medium | chronicle-binder/src/not_checked.rs:17-45 and chronicle-ast/src/lib.rs:132 and :176-198. Reproduced in CLI output. |
| 40 | `unreachable!` for a state the type admits | R, C 7.3 | UPHELD | Low | chronicle-lexer/src/lib.rs:715 against R14 (conventions.md:65). |
| 41 | D75 against `MAIN.T` | C 7.3 | UPHELD-ADJUSTED | Low | Reproduced (sqlite `MAIN.T`, snowflake `PUBLIC.T`). This is the default-schema note that M21 removes (roadmap.md:23). |
| 42 | The `PRAGMA` argument `users` is a `Keyword` token | C 7.4 (medium) | UPHELD-ADJUSTED | Low | sqlite.rs:240-250. The ticket required "same CST shape as today" (02-…md:31). In SQLite's grammar the argument is a pragma value, not a table reference. |
| 43 | Invariant generator is lexical only, with no fuzzing | R, C 8.2 (medium) | UPHELD | Medium | chronicle/tests/invariants.rs:14-18 has 34 atoms, and `SELECT` is the only keyword. The header (:3-5) says the generator targets "lexical edges". There is no cargo-fuzz or proptest. |
| 44 | R10 against verbatim snippets | R (low/medium) | UPHELD-ADJUSTED | Low | The snippet shows the source line, literals included. D59 (decisions.md:143) puts snippets only in `text`. `markdown` "top findings" is unspecified. |
| 45 | Bugs will grow along the roadmap | C 8.4 (high) | UNVERIFIABLE | Medium weight | It follows from #1, #16 and #17. It predicts more than the evidence shows. |
| 46 | Low switching value; personas already served | C 9, 10.2 (high) | UNVERIFIABLE | Moderate weight | Market inference. The "no release, nothing to depend on" part is true (R13 defers to the first release). |
| 47 | Certainty model (D10) as differentiator | R, A | UPHELD as design; UNVERIFIABLE as market value | n/a | decisions.md:74-81. The seed is in code: `Resolution::NotFound` against `Unknown` (chronicle-binder/src/model.rs:62-73). `Certain<T>` does not exist (grep). |
| 48 | Hook design guarantees (`Reported`, `wrap`, progress) | R, A | UPHELD, apart from the hang caveat in #4 | n/a | hook.rs:105-109 and :232-241; engine.rs:211. There are 17 tests (9 in chronicle-parser/src/hook_tests.rs, 8 in chronicle-dialect/src/hook_tests.rs). |
| 49 | Tests 479, clippy clean, 10 `lib.rs` with unwrap/expect lints, no `unsafe` | R, A, C | UPHELD | n/a | Re-run as above; grep finds the lint attribute in 10 of 17 `lib.rs` files and no `unsafe`. conventions.md:30 says 477. A gives the wrong line (:39) and a wrong explanation: the hook tests are 17 unit tests inside existing binaries, not 2 new binaries. A's "63/615" should be 62. |
| 50 | Dependency graph matches design.md | R | UPHELD | n/a | Every normal `[dependencies]` entry matches design.md:88-105. The parser→types and views→parser edges are dev-only. |

## 2. Findings the panel missed

1. **The "Postgres 20/207" figure measures the ANSI dialect, not Postgres.** `upstream_dialect` maps only `snowflake`; everything else, Postgres included, falls back to `Dialect::ansi()` (chronicle-benchmark/src/lib.rs:63-68). All three reports cite it as Postgres coverage. Ticket 08 already plans the fix (08-…md, Touches). So Chronicle's actual Postgres acceptance has never been measured.
2. **M20's done-when sets no parse rate** (spec.md:20). Statements that fail to parse are `Error`, so "nothing dropped" can hold at 10% acceptance.
3. **Lowering is inconsistent about counting.** Expressions in a `CREATE TABLE` column list are counted as `NotCheckedReason::ColumnExpression` (chronicle-ast/src/lower.rs:283-331). Expressions in a `SELECT` (list, `WHERE`, `GROUP BY`, `ORDER BY`) are dropped without a trace, unless they hold a subquery. The doc comment on `Select::not_checked` (chronicle-ast/src/lib.rs:242-244) says this is "so that no part of the statement is dropped". The fix pattern for #2 already exists in the same file.
4. **`bump` does nothing at end of input** (hook.rs:130-134), which makes the hang in #4 an easy mistake for a third-party hook, not a contrived one.
5. **`--compile` overflows at half the size `--check` does** (50k against 100k terms). The CST printer and tree walk recurse too, so the fix must cover walks, `Debug`/printing and drop, not only the parser.
6. **Nesting overflow cascades.** 5,000 nested parens give 129 errors (one `nesting_too_deep` and 128 follow-ons). A mentioned it but did not rate it. It conflicts with D10's "one root cause per cascade" (decisions.md:77, (23)).

## 3. Reviewer bias notes

**Reviewer (balanced).** The most accurate of the three.

- Every [V] claim I checked held, including line numbers (conventions.md:30; lexer :693/:715; design.md:124/:199).
- It missed the most important code defect, the false "0 part(s) not checked", which a single CLI run finds.
- It repeated the corpus numbers without noticing that Postgres is parsed with ANSI.
- It rated scope and M20 "high" with fair reasoning. If anything it was slightly generous: "Engineering discipline … holds in the code" overlooks the 11 `#[non_exhaustive]` and the `Named` fallback.

**Advocate.** Mostly honest, but its praise outran its evidence in four places:

- (a) "The README describes the state honestly" about "parser half is complete": contradicted by 11 of 11 everyday Postgres statements failing.
- (b) It cited "0 part(s) not checked" as evidence that "the claims discipline holds". That output is the clearest case of the claims discipline failing.
- (c) "Exhaustive public enums make a new variant a compile error at every match (R13)": false for 11 types.
- (d) Smaller factual slips: 63 for 62, conventions.md:39 for :30, and an invented explanation for the 477→479 drift.

Credit to it for listing its own caveats and for marking [P] honestly.

**Critic.** The strongest at finding defects.

- It alone found #2, #3, #4, #10, #17 and the dead milestone strings, and it reproduced them correctly.
- Its harshness ran beyond the evidence in places:
  - three "Critical" ratings for a pre-release, single-author project with no users (#1, #2, #18);
  - "dialect construct leaking into core" for two generic variants (#9);
  - "High" for a ticket that openly recorded its own supersession (#14);
  - a words-to-lines ratio presented as like units (#12);
  - treating deliberate, documented choices as bugs (`Arc::ptr_eq` #6; dev-dependencies that ticket 10 explicitly keeps #27).
- It called the unknown-table error a plain contradiction of D10 without weighing D10(6-7).
- Its market claims (#46) are unverifiable and stated as fact.

## 4. Final verdict on each area

**1. Chronicle as a whole.** The foundation is real and well built: a lossless CST, recovery, a nesting limit, rustc-quality diagnostics, typed hooks, and 479 green tests under deny-all clippy. Above the parser, the semantic layer is a table-name resolver. The README overstates the parser ("complete") and the CLI overstates what was checked. The project is credible but early, and today it is less honest than its own standards require in exactly the two places users would look first.

**2. Aims.** The aims are clear and bounded by explicit non-goals (D14, D65). The certainty model (D10) is a real differentiator on paper. But the five aims together amount to several products, with no ranking and no beachhead. Aim 5 ("no release needed") is already strained by a closed `Expectation` (#9) and closed `BindingOptions` (#21). The aims need one named first user and qualified wording.

**3. Roadmap.** It is well structured: user-visible outcomes, dependencies, and gaps tabulated by milestone. But it is unrealistic for one author. M20 is overloaded, puts behaviour-neutral re-layering before Postgres coverage, and has a done-when with no external corpus or parse-rate floor (#16, #17). The second dialect a dbt user needs is unscheduled until M31. The divergence table is honest but incomplete: it omits the dropped clauses and the hard-coded completeness.

**4. Implementation plan.** The ticket mechanics are excellent: slices, staged refactors, done-whens you can check with `cargo tree`. The tracer bullet did its job by exposing the layering flaw. The weaknesses: D90 leaves the binder/authoring boundary contradictory between design.md:124, ticket 10:22 and grooming 09:157 (#7); decisions are made well ahead of code, which causes churn (#13); and the measurement that should gate M20 is defined by the work it measures.

**5. How the code fits together.** The dependency graph is acyclic and matches the documented map. The typed-hook guarantees are real and tested. It is transitional: three grammar mechanisms, a public `HookEngine`/`ErrorId` to be deleted, and the binder taking the whole `Dialect`. All of these are acknowledged and scheduled. The open structural risk is #7: without a crate boundary, "the binder cannot branch on the dialect" stays a convention.

**6. Ease of use.** CLI diagnostics are genuinely good: spans, two labels, applicable fixes, `--short`. Weaknesses:

- the facade's headline example teaches the deprecated API;
- a hook repeats its first word three times;
- `node::<H>()` fails silently;
- the CLI is a set of mode flags whose about text is wrong.

For library users the AST cannot yet answer "which columns does this read". Fair for a pre-alpha; not yet usable as a product.

**7. Clean code.** The code is above average: consistent docs, test names that read as specifications, panics confined, no `unsafe`. Its own rules are broken in small but real ways:

- 11 `#[non_exhaustive]` against R13;
- `Named` prose against design.md:222;
- `unreachable!` against R14;
- dead milestone numbers in user-facing strings.

Each is cheap to fix and should be fixed by script.

**8. Reliability.** Good for what exists: generated lexical invariants, a two-way ratchet, typed errors, a nesting limit. Real gaps, in order:

- a process abort on long left-deep expressions (50k terms for `--compile`, 100k for `--check`);
- hooks that can hang, made easy by `bump` doing nothing at end of input;
- no grammar-aware fuzzing, since the generator knows only `SELECT`;
- no differential oracle, and the Postgres number does not even use the Postgres dialect.

Along the roadmap, correctness of binding depends on grammar fidelity that is not yet measured.

**9. Use cases.** The strongest near-term case is an offline, certainty-labelled CI gate for SQL and dbt projects. A lossless CST for Rust formatters and linters is real today. Migration-sequence checking is distinctive but far off (M27). Drift, statistics and lineage compete with mature tools. Today only syntax checking and single-file unknown-table checks exist, the latter with the completeness caveat.

**10. Ecosystem.** The differentiators (lossless CST plus owned AST plus semantic model, certainty as API, typed build-validated hooks) are plausible and not offered by sqlparser-rs, sqlglot or DataFusion as designed. The positioning omits the closest competitors (sqlglot, SQLMesh, SQLFluff/sqruff, Squawk/Atlas, libpg_query). There is no published crate. Switching value today is low, and how it grows is a market judgement nobody can verify yet.

## 5. The 10 actions that matter most

1. **Make the claims true now.**
   - Lower every un-lowered `SELECT` clause and expression as `NotChecked`, using the `ColumnExpression` pattern, so the CLI's count is honest.
   - Add the dropped-clause and hard-coded-`Complete` rows to the divergence table.
2. **Replace "the parser half is complete"** (README.md:27) with measured numbers.
3. **Measure Postgres properly before M20 work continues.**
   - Parse the upstream Postgres corpus with the Postgres dialect (pull M20-08 forward).
   - Fix an external corpus in advance (pg regression tests or a named dbt project).
   - Give M20's done-when a parse-rate floor.
4. **Reorder or split M20** so that Postgres coverage (06, 07, 08) is not behind four behaviour-neutral re-layering tickets. At minimum, make M20a (layer split) and M20b (Postgres AST) separate milestones with separate exits.
5. **Settle where binder and catalog sit relative to authoring** in the crate map (design.md:124, ticket 10:22), and enforce D21 by a crate boundary or a test, before M20-07 and M22.
6. **Remove the abort.** Cap expression-tree depth or build flat n-ary chains, make CST printing, walks and drops iterative, and add a 1M-term regression test across `--check`, `--compile` and `--project`.
7. **Harden the hook engine.**
   - Add a step budget that catches loops of `at`/`bump` with no progress at end of input.
   - Make `node::<H>()` for an unregistered hook an error.
   - Count hook depth.
   - Narrow the "cannot stall" doc.
8. **Choose one beachhead user and the second dialect now** (Q4). Keep M24 to M31 at direction level until M22 ships.
9. **Run one scripted consistency pass:**
   - `#[non_exhaustive]` (11 sites) against R13;
   - `Expectation::Named` against design.md:222, either by allowing an open, typed dialect expectation or by dropping the doc claim;
   - `M[0-9]+-` strings in user-facing text;
   - the facade doc example;
   - the CLI `about` text.

   Add a CI grep for milestone numbers in strings.
10. **Add grammar-aware fuzzing** with the corpus as seeds, and a libpg_query differential oracle (D86 allows oracles). Write the "why not sqlglot + SQLMesh" positioning paragraph alongside it.

## 6. Overall verdict

Chronicle is a well-engineered, carefully documented early-stage SQL front end. The parser, diagnostics and typed hooks are genuinely good and verified green. The semantic half is a table-name resolver. The reviewer's balanced picture is closest to the truth. The critic found the decisive defects but inflated several to Critical. The advocate praised two things that are in fact failures: the CLI's "0 not checked" count and the README's "complete".

The project's biggest risk is not code quality. It is that the product's central promise, "never lies, says unknown", is not yet kept by the code. On top of that, M20's plan neither measures nor prioritises real Postgres coverage, and the scope far exceeds one author. Fix the honesty gaps this week, measure Postgres properly, split M20, and choose one user and the second dialect. With that, Chronicle's niche is credible.
