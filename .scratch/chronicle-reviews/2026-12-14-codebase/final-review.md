# Final review of the judge's verdict

All paths are relative to `/Users/abuadan/Github/monorepo/`. I worked read-only. I rebuilt `chronicle-cli`, re-ran the test suite and ran the CLI myself. Scratch inputs are in `/private/tmp/claude-501/s/239200627941/scratchpad/fv/` and `/private/tmp/claude-501/s/239200627941/scratchpad/pgc/`.

## 1. Validation status

**VALIDATED WITH CORRECTIONS.**

Every High ruling, every rejection and every "missed by the panel" finding holds in substance. The corrections are:

- one wrong count that matters: the R13 breaches are 3 enums, not 11;
- one piece of invalid evidence, though its conclusion still holds;
- one claim about the plan that is partly wrong: M20 order;
- one missed finding whose impact is overstated: Postgres measured with ANSI;
- a few small citation slips.

None of them changes the overall verdict.

## 2. Rulings checked

| # | Ruling | Status | Evidence |
|---|---|---|---|
| T | Tests: 479 passed, 0 failed, 42 result lines | Confirmed | Re-ran `cargo test --locked -p chronicle -p 'chronicle-*'`: 479 / 0 / 42. conventions.md:30 still says 477. |
| 1 | README "complete" overclaims (High) | Confirmed | README.md:27. accepted.txt has 62 cases (pg 20, sf 29, hive 6, dbx 5, bq 2) out of 615. I re-ran all 11 of C's statements with `--dialect postgres`: all exit 1. One aside: `SELECT a::int`, `LIMIT … OFFSET`, `serial`, `now()` and `RETURNING` on INSERT pass under **both** postgres and ansi. ANSI accepting `::` is itself a small D43 smell that nobody raised. |
| 2 | "0 part(s) not checked" is false (High) | Confirmed, with context | `--project "CREATE TABLE t (a int); SELECT nonexistent FROM t WHERE zzz = 1"` prints `checked 1 file(s): 0 error(s), 0 part(s) not checked` and exits 0. A subquery in the select list *is* counted (1 part). `Select` is `from`, `not_checked`, `loc` (chronicle-ast/src/lib.rs:238-247); `lower_select` never looks at the list or WHERE (chronicle-ast/src/lower.rs:408-433). **Missing context:** M20-06 already schedules the place for every clause (`.scratch/chronicle-m20-base/issues/06-owned-ast-shape.md`, Goal and Touches). The defect is the false count today plus the missing divergence row, not an unplanned gap. High still stands. |
| 3 | Stack overflow on `+` chains (Medium, High before M30) | Confirmed | 50k terms: `--check` 0, `--compile` 134 (overflow), `--project` 0. 100k terms: all three 134. **Evidence error:** the judge's prefix-chain test (`scratchpad/judge/neg.sql`) is `SELECT -----…`, and `--` starts a line comment, so it tested an empty select. With spaced `- - - … 1` × 100k I get `nesting_too_deep` and exit 1, and `NOT` × 100k exits 1. So the conclusion holds, but not on the judge's evidence. |
| 4 | Hook can hang; `bump` does nothing at end of input (Medium) | Confirmed, and stronger | hook.rs:130-134 doc; engine.rs:251-253 → parser.rs:214-218 (`if let Some(token)`). Progress is checked only after the hook returns (engine.rs:205-212). **Addition:** `ParserApi` has no `at_end` (no match for `at_end`/`eof` in hook.rs), and `Terminal` has no end-of-input variant (spec.rs:1235-1241). So a hook author cannot even write the safe loop guard. |
| 5 | Unknown ErrorId labelled no-progress (Low) | Confirmed | engine.rs:207-209. |
| 6 | `Arc::ptr_eq` REJECTED | Confirmed | hook.rs:326-330 documents "the same registration". |
| 7 | D90 binder/catalog vs authoring ambiguity (Medium) | Confirmed | design.md:199 (declarations "read by binder, type checker, catalog"); design.md:124 (binder and catalog depend on language only); 09-groom:26, :157, :296 ("above authoring"); 10-dialect-layer-split.md:22 ("tests below authoring: … catalog and binder tests"). It is a real contradiction. Ticket 10 is the next open ticket in the chain, so this is urgent; see the ranking. |
| 8 | `Expectation::Named` vs "no prose fallback" (Low-medium) | Confirmed | design.md:222; expectation.rs:36-37; engine.rs:565, 685, 700, 713. Pre-existing: `HEAD:chronicle-parser/src/error.rs:100`. No dialect in `chronicle-dialects` uses `Named(`. |
| 9 | `Number`/`LiteralOrWord` (Medium) | Confirmed | expectation.rs:32-35. |
| 10 | `#[non_exhaustive]` vs R13: "11 occurrences" (Low) | **Corrected** | The 11 sites are right, but only **3 are enums**: `Delimiter` (error.rs:86), `RelatedKind` (error.rs:115) and `Expectation` (expectation.rs:12). The other **8 are structs**: `ClauseSpec`, `FormSpec`, `FormSlot`, `SourceSpec`, `SourceSlot`, `TokenForm`, `ClauseSlot` (spec.rs) and `TypeSpec` (type_catalog.rs:30). R13 (conventions.md:63) covers "public enums, specification enums included". So the R13 breach is 3 types, and A's "compile error at every match" is false for 3, not 11. C's "six spec structs" should be seven. The ruling's direction and Low severity stand. |
| 11 | Unknown table vs D10/README:9 (Low-medium) | Confirmed | chronicle-cli/src/lib.rs:175 `InMemoryCatalog::new(Completeness::Complete)`; README.md:40-49. |
| 12/13 | Docs ratio (Medium); churn (Medium) | Confirmed | 581a9f8, 8bae02f and 086e97e are all dated 2026-12-04. The two Mediums double-count one cause, decide-ahead. I would fold #12 into #13. |
| 14 | Tracer went against its ticket (Low) | Confirmed | ParserApi is in chronicle-dialect/src/hook.rs. |
| 16 | M20 overloaded; behaviour-neutral tickets before Postgres coverage (High) | Confirmed, **partly corrected** | spec.md:29: "02 → 09 → 10 → 11 → 12 → 03 … **04, 05, 06 and 08 can run alongside it. 07 needs 03, 06, 08 and 10.**" Only **07** is behind the re-layering. 06 and 08 are not. 09 is already resolved. Action #4's "(06, 07, 08) behind four re-layering tickets" is therefore wrong for 06 and 08. 10, 11 and 12 each say results are "unchanged" (10:41, 11:30, 12:26). |
| 17 | Done-when can be met by choosing the corpus; no parse-rate floor (High) | Confirmed | spec.md:20; corpus/postgres.jsonl has 2 lines. |
| 18 | Scope vs capacity: "93 commits, 78 co-authored" (High) | Confirmed, small count slip | `git log --author="Abu Adan" -- rust/crates/chronicle*` gives 93. Claude co-authored on the same path gives **79**, not 78. The repo has 102 commits by Abu Adan and 80 with Claude. Immaterial. |
| 19, 22 | No full second dialect until M31; aims spread (High) | Confirmed | Strategic. Severities are consistent with each other. |
| 21 | Aim 5 vs closed `BindingOptions` (Medium) | Confirmed, but **a decision covers it** | README.md:13 says "no fork and no parser to write", not "no release". The phrase comes from the design.md:265 heading. D90 (decisions.md:54) explicitly accepts the trade-off: "There is no code escape hatch: what a declaration cannot say is `Unknown(NotChecked)`… the vocabulary grows by real cases." This is a recorded, deliberate limit, so I would rate it **Low-medium** and treat it as a wording fix for aim 5, not a tension. |
| 24 | Positioning omits sqlglot and others (Medium) | Confirmed | No match in rust/crates/chronicle/*.md. |
| 26, 28, 31, 32, 36, 37, 39, 40 | Small findings | Confirmed | chronicle-source/src/lib.rs:21; chronicle-lexer/src/symbol.rs:11; hook.rs:226-228 vs design.md:164; sqlite.rs:40, 80, 85; chronicle/src/lib.rs:14-23 (`name!`, `ClauseSpec`); CLI `about` "print its concrete syntax tree"; not_checked.rs:17-45 (M7-04/05/08); lexer lib.rs:715. |
| 27 | Binder/catalog dev-dependency REJECTED | Confirmed | 10-dialect-layer-split.md:22 keeps the dev-dependency on purpose. |
| 35 | `saturating_add` (Low) | Confirmed | syntax.rs:508-513 (the judge's 510-513 is near enough). |
| 48/49 | 17 hook tests; lint attribute in 10 of 17 lib.rs; no `unsafe` | Confirmed | 9 + 8 `#[test]`; 10 of 17 files have `clippy::unwrap_used`. |
| M1 | Missed: Postgres number measures ANSI | Confirmed mechanism, **impact overstated** | chronicle-benchmark/src/lib.rs:63-68 maps only snowflake. I parsed all 207 upstream Postgres cases with `--dialect postgres`: **20 accept, the identical set** to the 20 `postgres_*` ids in accepted.txt (`diff` is empty). "Never measured" was true, but the number does not change. 08 already plans the switch (08-…md, Touches line 3). |
| M2 | No parse-rate floor | Confirmed | spec.md:20. |
| M3 | Inconsistent counting (ColumnExpression vs SELECT) | Confirmed | lower.rs:283-331 vs 408-433; doc lib.rs:242-244. |
| M4 | `bump` at end of input | Confirmed | See #4, plus the missing `at_end`. |
| M5 | `--compile` overflows at half the depth | Confirmed | 50k terms: `--compile` 134, `--check` 0. |
| M6 | 5,000 parens give 129 errors | Confirmed count, **mis-cited decision** | 1 `nesting_too_deep` + 128 `expected ')'`. But D10(23) is "Summaries and the language server rank root causes", about `Unknown` propagation (decisions.md:77; design.md:320 ties "one root cause instead of a cascade" to D9). It is not about parse-error cascades. The better anchor is D78 parser recovery ("reports one error and skips"). Still Low. |

## 3. Errors in the judge's verdict

1. **#10 / bias notes / action 9:** "11 `#[non_exhaustive]` against R13". Only 3 of them are enums. The 8 structs are outside R13's text. Fix the 3 enums, and make a separate decision about the 8 structs.
2. **#3 evidence:** the "`-` × 100k" test file is a SQL line comment (`SELECT ------…`). The claim that prefix chains are capped is true, but only shown by spaced `- - …` and `NOT NOT …`.
3. **Action 4 / #16:** says Postgres coverage "(06, 07, 08)" is behind the re-layering. spec.md:29 lets 06 and 08 run in parallel; only 07 waits on 10 and 03 (and so on 11 and 12).
4. **Missed #1:** implies the Postgres figure might be wrong. Measured with the Postgres dialect, it is the same 20/207, the same ids.
5. **Missed #6:** cites D10(23) as "one root cause per cascade". That item is about ranking `Unknown` root causes, not parse errors.
6. **#21:** attributes "no release needed" to README aim 5 (README says "no fork"), and does not credit D90's explicit "no code escape hatch" trade-off.
7. **#2:** does not mention that M20-06 already schedules the clause places. The fix is interim honesty, not new design.
8. **#18:** 78 co-authored commits should be 79 for the chronicle path. Trivial.
9. **Consistency:** #12 and #13 both rate Medium for one cause, decide-ahead churn, so they double-count. Otherwise the severities are mutually consistent: strategic items High, pre-release code defects Medium/High, hygiene Low.

## 4. Adjusted top 10 actions

I mostly confirm the judge's list. I make two moves and one merge.

1. **Make the claims true now.** Count the un-lowered select list, WHERE, GROUP BY, HAVING and ORDER BY as `NotChecked` (the `ColumnExpression` pattern) until M20-06 lands. Add divergence rows for the dropped clauses and the hard-coded `Complete`.
2. **Replace "the parser half is complete"** (README.md:27) with the ratchet numbers.
3. **Settle binder/catalog vs authoring before M20-10 starts** (design.md:124, 10:22, 09:157). It is up from 5, because 10 is the next ticket in the chain and fixes the crate graph.
4. **Re-plan M20's exit.**
   - Merge the judge's 3 and 4.
   - Give the done-when an external corpus and a parse-rate floor.
   - Let 07's Postgres lowering start without waiting for 11 and 12 where possible, or split M20a (layer split) from M20b (Postgres).
   - Do 08 now; it is already unblocked. Note that the dialect switch alone will not move the 20/207.
5. **Remove the abort.** Flat n-ary chains or a depth cap, iterative print, walk and drop, and a 1M-term test across `--check`, `--compile` and `--project`.
6. **Harden hooks.**
   - Add `at_end` to `ParserApi`.
   - Add a step budget.
   - Make `node::<H>()` for an unregistered hook an error.
   - Count hook depth.
   - Narrow hook.rs:14-15.
7. **Choose one beachhead user and the second dialect** (Q4).
8. **Scripted consistency pass.**
   - `#[non_exhaustive]` on the 3 enums (and decide on the 8 structs).
   - `Named` vs design.md:222.
   - `M7-0x` strings.
   - The facade example.
   - The CLI `about` text.
   - A CI grep.
9. **Grammar-aware fuzzing and a libpg_query differential oracle.**
10. **Positioning paragraph vs sqlglot/SQLMesh/SQLFluff/Squawk.** Also qualify aim 5 per D90's "no code escape hatch".

## 5. Final statement

The judge's verdict is sound and can be relied on. I reproduced its decisive findings:

- the CLI reports "0 part(s) not checked" while it drops the select list and WHERE;
- a stack-overflow abort at 50k `+` terms with `--compile` (100k with `--check`);
- `bump` does nothing at end of input, and `ParserApi` has no way to test for it, so hooks can hang;
- only Snowflake is mapped in `upstream_dialect`;
- D90 is genuinely contradictory about binder/catalog vs authoring;
- 479 tests pass.

Corrections:

- Only 3 of the 11 `#[non_exhaustive]` items breach R13; the other 8 are structs.
- One of the judge's test inputs was a SQL comment.
- Only M20-07, not 06 or 08, is blocked behind the re-layering tickets.
- Parsing the upstream Postgres corpus with the real Postgres dialect gives the same 20 of 207.
- Aim 5's limit is a trade-off D90 records explicitly.

The overall picture stands: a well-built parser and diagnostics layer, with honesty gaps in the CLI and README, an M20 plan that does not measure real Postgres coverage, and scope well beyond one author. The first priorities are to fix the false count and the README claim, then settle the binder/authoring boundary before starting M20-10.
