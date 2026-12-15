# Judge: Chronicle tickets panel

I ruled on the current files: the M20 spec, 07, 08, roadmap.md and D86 as they stand after the floor change. Paths are relative to `/Users/abuadan/Github/monorepo/`. Abbreviations:

- `m20/NN`, `m21/NN` and `m22/NN` are `.scratch/chronicle-mNN-*/issues/NN-*.md`;
- `dec` is `rust/crates/chronicle/decisions.md`;
- `des` is `design.md` in the same folder.

I checked everything read-only. Where I ran something, I say so: `cargo tree --offline` once, plus greps and reads.

## 1. Rulings

| # | Finding | Sources | Ruling | Final severity | Evidence |
|---|---|---|---|---|---|
| 1 | M20-10's done-when "a dialect with no `.extends` parses no query" cannot pass before 12 | Reviewer | UPHELD | Medium | m20/10:20 keeps ANSI's grammar "in the parser until 12", while m20/10:13 and :39 ask for the check. `SELECT`, `WITH` and `FROM` are hard-coded at `chronicle-parser/src/grammar/select.rs:26` and `grammar/query.rs:64-70`: 16 `Keyword::` uses in 6 grammar files. It could only pass through an unstated scaffold flag. Move the bullet and the slice phrase to 12. |
| 2 | 10's `cargo tree -e normal -p chronicle-views` check is already true | Critic | UPHELD-ADJUSTED, Low | Low | I ran `cargo tree --offline`: no `chronicle-parser`. The parser is a dev-dependency only (`chronicle-views/Cargo.toml:11-12`). The check is worthless as a progress test but fine as a regression guard. Replace it with "no crate below authoring has `chronicle-authoring` or `chronicle-dialects` in its normal tree". |
| 3 | The binder's inputs disagree: `&Words` against `&BindingOptions` | Reviewer, Critic | UPHELD | Low-Medium | m20/10:21 says `&NameRules`, `&Words` and a name label. D21 (`dec:32`), D90 (`dec:53`) and the M22 spec (`:43`) say `&NameRules`, `&BindingOptions` and a label. **All three missed** that `des:124` already gives the reconciled list: `&NameRules`, `&Words`, `&BindingOptions`, the declarations and "a display-only `DialectLabel`". Align D21, D90:53, 10:21 and the M22 spec with `des:124`. The code needs `Words`: `chronicle-binder/src/suggest.rs:289` calls `is_reserved_as_name`. |
| 4 | "The dialect's name as a label" defeats D21 | Critic | UPHELD-ADJUSTED | Low | The binder uses the name only in messages (`bind.rs:109`, `:182`; `error.rs:104`). `des:124` already makes it a display-only `DialectLabel`, so the fix is wording in 10:21 and the M22 spec `:43`, not a design change. |
| 5 | M22-07 and M22-08 form a cycle | Reviewer, Critic | UPHELD-ADJUSTED | Low-Medium | Neither ticket blocks the other (m22/07:5 and m22/08:5), so this is not a `Blocked by` cycle; it is a mutual dependency with no order. m22/07:26 needs `*` "(with 08)", and m22/08:20 defers view timing to 07. Fix: 07 is blocked by 08, and 08 does plain `*`. The reviewer's table (reviewer.md:57) wrongly says each blocks the other. |
| 6 | M22-03 and M22-05 use 09's states without being blocked by 09 | Reviewer, Critic, Advocate (for 05) | UPHELD | Medium | m22/03:5 and :21 ("09 supplies the states"); m22/05:5 and :31. m22/08:5 *is* already blocked by 09, so the reviewer's "block 08" is moot. |
| 7 | M22-02 lacks a blocker on M20-10 | Reviewer | UPHELD-ADJUSTED | Low | m22/02:5. roadmap.md:60 ("Needs M20 and M21") makes the order implicit, but the frontier reads `Blocked by` lines only (`docs/agents/issue-tracker.md:28-29`). |
| 8 | `BindingOptions` has no owner, and M21-03 builds its first option | Critic; Reviewer (05 side) | UPHELD | Medium | m21/03:20 has dialects declare always-searched schemas. D21 (`dec:32`) and the M22 spec `:43` call searched schemas a binding option. m20/10:29 says it "arrives with its first option in M22". **Chosen fix:** M21-03 creates `BindingOptions` with searched schemas; M22-05 adds alias visibility. |
| 9 | M21-04 needs M21-03's fully qualified keys | Critic | UPHELD | Low-Medium | m21/04:25 against m21/04:5; full qualification is m21/03:18. |
| 10 | Stale references | All | UPHELD | Low | m21/01:51 "(05)"; m21/01:52 `[rules]` "(M24, M27, M28)", though `[rules]` arrives in m22/12:19; m21/03:39 `chronicle-dialect` docs (deleted by m20/10:24); M26 spec:23 "`standard`"; m20/16:11-13 line numbers inside a file 10 deletes. |
| 11 | M20-06 is a milestone in one ticket | All (Advocate concedes) | UPHELD | High | m20/06:16-22. The owned AST today is `lib.rs` plus `lower.rs`, with `Statement` holding 4 variants. |
| 12 | 06's "`Display` for a target dialect" contradicts D90 | Critic | UPHELD-ADJUSTED | Medium | It is undesigned, not a contradiction. A printer may take a dialect *part* by value, as `lower` does (`dec:53`), so "no crate names a dialect" is not broken. But `Display::fmt` cannot take a part, D90's parts list has no printing part, and D73's relative precedence (`dec:48`) means re-inserting parentheses needs dialect levels. No milestone from M21 to M31 consumes AST printing (grep of the specs). `des:138` does promise "printing back to SQL". Defer it to its own ticket after a design decision. |
| 13 | 06 lacks a `Blocked by` despite needing 08 | Reviewer | UPHELD | Low | m20/06 has no `Blocked by` line at all, yet m20/06:33 cites 08. The frontier would pick 06 early. |
| 14 | 07 is unsized now that `pg_dump` is in the corpus | Critic, Reviewer | UPHELD | High | m20/08:20 lists `pg_dump --schema-only`. m20/07:29-30 require 95% parsed and no `DialectSyntax`. m20/07:22 names only expression and DML forms, and "the exact list is this ticket's first output". `pg_dump` output is dominated by `SET`, `set_config`, `CREATE SEQUENCE`, `ALTER TABLE ONLY … ADD CONSTRAINT`, `OWNER TO`, `CREATE INDEX … USING`, `CREATE FUNCTION $$…$$`, `COMMENT ON` and `GRANT`. That is standard `pg_dump` behaviour (inferred, not run here). The work stays bounded because m20/07:13 already allows a declared statement `Extension`. Split by family. |
| 15 | New Postgres *parsing* is hidden in a lowering ticket | Reviewer | UPHELD | High | m20/07:13 "parses through a Postgres hook and lowers"; m20/03:25 ports only existing rules. |
| 16 | Postgres value waits behind a chain of behaviour-neutral tickets | Critic, Reviewer, Advocate (concedes) | UPHELD-ADJUSTED | High | m20/07:5 → 03 → 12 → 11 → 10, each saying "unchanged" (m20/10:9, 11:30, 12:26, 03:33). The order is forced for clause-level syntax (`.clause::<AnsiSelect>`, `dec:52`) but **not** for statement-level hooks, which 02 already proved. Since `pg_dump` statements are mostly statement-level, the reviewer's "statement hooks right after 10" now carries most of the floor. I prefer this over the critic's M20a/M20b split, which adds process without changing the order. |
| 17 | The frozen corpus's "separate file" rule contradicts D86 | Critic | UPHELD | Low-Medium | m20/08:20 against D86 (`dec:153`, "one file per dialect") and 08's own title (m20/08:1). The critic's `frozen: false` marker would break D86's "entries have only `id` and `sql`". **Chosen fix:** one `postgres.jsonl`, plus a generated `postgres.frozen-m20.txt` listing the frozen IDs, in the same pattern as `accepted.txt`. |
| 18 | The floor mixes cases and statements | Critic | UPHELD | Medium | m20/08:21 and spec:20 say "per statement", while D86 entries are cases (`dec:153`). Require one statement per entry, split once at freeze time by a method independent of Chronicle's parser, with the method recorded next to the source list. |
| 19 | The "upstream rate never below its start" clause is redundant | Critic | REJECTED | n/a | The accepted-list can be regenerated after a loss (m20/08:18: "fails until the list is refreshed"). The rate floor (spec:20, m20/07:31) is what stops a refresh from quietly accepting a net regression. |
| 20 | Two separate dbt builds (08 and M22-01) | Critic | UPHELD | Medium | m20/08:20 and m22/01:29. Run M22-01 now and feed both. Commit the outputs and record the dbt version; no build-time dependency on dbt, so the Bazel-pinned-tools rule is respected. |
| 21 | D58 and dbt `__dbt_tmp` | Critic | UNVERIFIABLE from the repo | Medium-High weight | No dbt project, fixture or `target/run` output exists in the repo; the grep hits only docs and tickets. My understanding of dbt-postgres table and view materialisations agrees with the critic: the run file holds `create … "<model>__dbt_tmp" as (…)`, and the rename happens in separate adapter calls. If so, D58's claim 1 (`dec:143`) fails for every ref. m22/01:24 lists `__dbt_tmp` only as a false-finding source. Promote it to a named threat to claim 1, run 01 first, and mark D58 provisional. |
| 22 | M20-15 leaves the depth rule open; flat n-ary chains | Reviewer, Critic | UPHELD | Medium-High | m20/15:18 says "choose one rule". `MAX_DEPTH = 256` is at `parser.rs:42`. A cap on chains would reject long generated `OR` chains. Decide on flat n-ary nodes for same-level, left-associative chains, block 06 on that decision, and keep iterative CST printing as a backstop. |
| 23 | 15 is unordered against the AST it must cover | Reviewer, Critic | UPHELD | Medium | m20/15:5 is empty, while m20/15:17 lists AST `Drop`, equality and visitors, which do not exist yet (`lower_select` at `lower.rs:408-433` holds no expressions). |
| 24 | 11 against 16: the progress guarantee is copied before it is fixed | Critic, Reviewer | UPHELD | Medium | m20/11:27 tests progress at every place. m20/16:11 shows that guarantee is broken, and m20/16:13 itself names 11. Spec:30 says only "16 follows 10". **Chosen fix:** 16 blocks 11 and stays a separate ticket. I reject the reviewer's alternative of folding 16 into 10, because 10 must be behaviour-neutral (m20/10:9) and 16 changes behaviour (`bump` errors). |
| 25 | 11 slices horizontally; merge with 12 | Reviewer (merge into 12), Critic (add places as 12 needs them) | UPHELD | Medium | Both reports want the same thing: no place without a user. **Chosen fix:** replace 11 and 12 with three vertical tickets, each adding a place, porting ANSI at it and moving its tests: (a) statement and query term; (b) expressions (atom, prefix, infix); (c) table factor and join. This keeps tickets small, which one merged ticket would not. |
| 26 | The T-SQL `GO` test | Critic, Reviewer | UPHELD-ADJUSTED | Low | D90 itself names `GO` (`dec:51`), so typed separators are decided work. The *test* should not imply T-SQL is planned. Use a test-only separator. |
| 27 | No performance guard on hooks-everywhere | Reviewer | UPHELD | Low-Medium | No done-when in m20/11 or m20/12 checks speed. The Criterion target exists (m20/08:30). |
| 28 | 16's no-progress budget is a heuristic; prefer a structural fix | Critic | REJECTED | n/a | m20/16:22-24 already makes misuse impossible where types can do it. A loop that only calls `at` cannot be prevented by types, so the budget (m20/16:23) is the only guard, and a hang in the language server is worse than a magic number. |
| 29 | 13: the test at `not_checked.rs:93` breaks | Reviewer | UPHELD | Low | `chronicle-binder/src/not_checked.rs:93` asserts `"M7-04"`, which conflicts with m20/13:33. Add it to Touches. |
| 30 | 13's token invariant cannot be met as written | Critic | UPHELD-ADJUSTED | Low | m20/13:32. Keywords such as `SELECT` belong to no clause "part" unless parts are clause-node spans. Define "part" as the clause node's span, keyword included. Also make the invariant permanent across corpora, as the reviewer says. |
| 31 | 13 double-counts subqueries | Critic | REJECTED | n/a | m20/13:25 prescribes the existing outermost-first walk, and `lower.rs:449-458` skips nodes inside recorded ranges. One sentence saying "outermost wins" is enough. |
| 32 | 13 lacks a SCAFFOLD marker | Critic | UPHELD-ADJUSTED | Low | R14 (`conventions.md:64`). The reason may survive 06, since 06 still leaves clauses `NotChecked`, so mark only the interim lowering, not the `Clause` reason. |
| 33 | 14 and 08 both own `upstream_dialect` | Reviewer, Critic | UPHELD | Low | m20/14:17 and m20/08:19. **Chosen fix:** 14 owns it, because it runs first and needs the number, and 08 drops the line. I reject the reviewer's "08 owns it, 14 docs-only": 14 is first by priority (spec:30). |
| 34 | 14 puts counts in three documents | Critic | UPHELD | Low | roadmap.md:14 says counts live in one place; m20/14:13 and :19 put them in three. README gets a dated headline with a link; the full counts stay in conventions.md. |
| 35 | Mapped spans in M20 have no consumer | Reviewer, Critic | UPHELD | Medium | m20/05:17 and spec:26. The first producer is M27-03 (placeholders). M22 never uses them; roadmap.md:52's justification does not hold. |
| 36 | 04 should be blocked by 10 | Reviewer, Critic | UPHELD | Low | m20/04:5 against m20/10:19 and :23. By the frontier rule, 04 is picked before 13 (`issue-tracker.md:29`). |
| 37 | The frontier rule contradicts the priority of 13 and 14 | Reviewer | UPHELD | Low-Medium | `issue-tracker.md:29` "first by number wins"; 04, 05 and 06 come up before 13. |
| 38 | `IF EXISTS` gating sits in a lint milestone | Critic, Reviewer | UPHELD-ADJUSTED | Low-Medium | m20/03:26 against M26 spec:23. A parse change belongs with 03's other leaks. Add the reviewer's "valid in postgres…" hint, because `ansi` is the default. |
| 39 | 10's `parse(source, &syntax)` cannot lex | Critic | UPHELD | Low-Medium | m20/10:18 against `dec:53`, where `LexicalConfig` stays in the lexer and `Words` is language data. Say whether `Syntax` holds them, by `Arc`, or `parse` takes them. |
| 40 | Binder above authoring is a premature dependency | Critic | REJECTED | n/a | The binder already reaches the parser through `chronicle-ast` (`chronicle-ast/Cargo.toml` depends on `chronicle-parser`). D90 (`dec:57`) decided this. |
| 41 | M21-03: `--project` with no `chronicle.toml` is undefined | Reviewer | UPHELD | Medium-High | M21 spec:27 promises `--project` keeps working. m21/03:18 requires every key fully qualified, and spec:20 says an unstated schema is `Unknown(NoSource)`. So `CREATE TABLE t; SELECT * FROM t`, the README demo and M20-13's own example, have no defined result. |
| 42 | M21-03's `pg_catalog` function test comes before functions exist | Reviewer, Critic | REJECTED | n/a | m21/03:30 already says "(tested with a dialect-declared always-searched schema)". At most, reword it. |
| 43 | `rayon` in the tracer | Reviewer, Critic | UPHELD-ADJUSTED | Low | m21/01:37. D84 approved it, but nothing has measured a need, and it adds work to keep output order deterministic. Defer it. |
| 44 | Trivial or speculative done-whens in M21 | Critic | UPHELD-ADJUSTED | Low | m21/01:44 is fine as a regression guard. m21/04:19's field is cheap; keep it. M21 spec:19 "findings differ" is vague; name one finding. |
| 45 | `-- chronicle:` directives have no shared grammar | Critic | UPHELD | Medium | m21/02:19; `des:545`, `des:576`; D53. Define one grammar in M21-02. |
| 46 | `ObjectKey` is reshaped by six tickets | Critic | UPHELD-ADJUSTED | Low | Adding variants one slice at a time is normal. Only the crate home needs deciding once, in M22-02 (m22/02:19 already defers it to the crate map). |
| 47 | M22-11 operator tree is in the wrong milestone | Reviewer, Critic | UPHELD | Medium | It has no M22 consumer. It duplicates M24-3 (M24 spec:34); m22/11:20 already derives the same properties. Move it to M24 as ticket 3. |
| 48 | 11's CTE-equals-subquery requirement against D28 | Critic | UPHELD-ADJUSTED | Low | D28 (`dec:33`) forbids rewriting. m22/11:19 keeps "which step produced it", so this is an equality definition, not a rewrite. It still presumes single-use inlining with no consumer; drop it until M24 needs it. |
| 49 | 11's well-formedness check serves a non-goal | Critic | UPHELD-ADJUSTED | Low | D14 (`dec:142`) decided the check, and README:15 and :23 support third-party planners. The ticket is right in principle; only its timing is early. Move it with 11. |
| 50 | M24's planner door check is "for a non-goal" | Critic | REJECTED | n/a | README:15 ("so others can build a planner on it") and README:23. Keep it last in M24. |
| 51 | M22-12 fix blocking is premature | Reviewer, Critic | UPHELD | Low-Medium | m22/12:20 and :33. D63's (`dec:128`) producers are M26 rules. |
| 52 | M22-09 is oversized; provenance variants have no producers | Reviewer, Critic | UPHELD | Medium | m22/09:17-23. Observed provenance needs M28, asserted M24, built-in M23. R14 forbids dead variants. |
| 53 | M22-03 should be split | Reviewer | UPHELD | Medium | m22/03:17-23 covers five concerns. |
| 54 | View policies are in both M22-07 and M24-5 | Reviewer, Critic | UPHELD | Low-Medium | m22/07:19; M24 spec:18 and :36. |
| 55 | M22-13 should be deferred | Reviewer | UPHELD-ADJUSTED | Low | It is absent from M22's done-when (spec:32-36). Keep it in M22 but last and optional. The user moved it here deliberately (m22/13:31). |
| 56 | Built-ins "in the catalog" against D29 | Critic | UPHELD-ADJUSTED | Medium | D11 (`dec:84`, "catalog entries … looked up like user objects") and D23 (`dec:44`, "resolved against the catalog") contradict D29 (`dec:94`, no catalog lookup under binding) in wording. D90 (`dec:55`) already holds the resolution: built-ins are declarations, and the catalog mirrors them. This is a fix to text in D11, D23, m20/07:20 and M23 spec:18, not to the architecture. |
| 57 | M27's Q1 timing | Reviewer, Critic | UPHELD | Low | M27 spec:26 against ticket 6 (`:41`). |
| 58 | M29 ordering of fingerprints and renames | Critic | UPHELD | Low | M29 spec:31 and :39-43; D39 uses fingerprint evidence. |
| 59 | No second dialect until M31 | All | UPHELD-ADJUSTED | Medium | M31 spec:19 and :23-24. Ticket 03 already ports Snowflake and SQLite, which partly tests D90. Split "choose and parse a second dialect" out of M31, and run its corpus and parse half after M22. |
| 60 | Adoption features come late (`json`/`sarif`, baseline, LSP) | Reviewer, Critic | UPHELD-ADJUSTED | Medium | M25 spec:33-34; M24 spec:39-41. Pull `json`, `sarif`, acceptances and the baseline to just after M22-12. Moving the language server earlier is the user's strategic call. |
| 61 | Missing tickets: Q2, fuzzing, consistency pass | Reviewer, Critic | UPHELD | Low-Medium | roadmap.md:117 (Q2 due before M20 ends) has no ticket. "fuzz" appears only at m20/15:30. `#[non_exhaustive]` sits on 3 enums (`chronicle-parser/src/error.rs:86`, `:115`; `chronicle-dialect/src/expectation.rs:12`) against R13. `Expectation::Named` (`expectation.rs:37`). |
| 62 | `InMemoryCatalog::new(Completeness::Complete)` is never named | Critic | UPHELD | Low | `chronicle-cli/src/lib.rs:175`. Name it in M22-09's Touches. |
| 63 | Grooming outpaces code | Critic | UPHELD-ADJUSTED | Medium | Five of the last six commits are docs (c57cf88 through c116a75), and m20/09 is 451 lines. But c116a75 carried the rename, and the working tree holds M20-02 code. Freeze M20's tickets after this panel. |
| 64 | Grep done-whens are gameable | Critic | REJECTED | Low | Each is paired with a behavioural check, for example m20/12:26 with :27, and m21/03:27-30 with :31. |
| 65 | 13 "Blocked by:" is an empty line | Advocate | UPHELD | Cosmetic | m20/13:5 and 14:5. m20/05 and m20/06 have no line at all. |

## 2. Verdict per ticket

| Ticket | Verdict | Change |
|---|---|---|
| M20-01, 02, 09 | keep (resolved) | none |
| M20-03 | revise | Drop the done-when bullet that repeats 11 (m20/03:34). Take the `IF [NOT] EXISTS` gating from M26, with a "valid in postgres" hint. |
| M20-04 | revise | Blocked by 10. |
| M20-05 | split | 05a, the source set (disk and memory), stays and is needed by M21-01. 05b, mapped spans, moves to M27-03. Remove spec:26. |
| M20-06 | split | 06a: query core with expressions, operator identity, `Wildcard`, written equality and visitors. 06b: DML, DDL, constraints, effects, `GRANT`, `COMMENT`, plus the `QUALIFY` and `LATERAL` shapes. 06c (later, not an M20 gate): `Display` after a printing-part decision. Drop `PIVOT`, `UNPIVOT` and path access until a dialect lowers them. Blocked by 15's decision. 06a's no-panic done-when needs 08. |
| M20-07 | split | 07a: `LowerHook`, `Lowering`, one registration, and statement-`Extension` declarations (effects), proved on Snowflake `QUALIFY`. 07b: Postgres statement-level hooks driven by the frozen corpus, after 10 and 16. 07c: clause and expression hooks, after the ANSI port and 03. 07d: lowering, plus the floor report in the Answer. Defer relation-producing `Extension` content to M22, and `@stage` to later. |
| M20-08 | split | 08a: accepted-lists, Postgres via the Postgres dialect, and the Snowflake merge. This is the only part 12 needs. 08b: the frozen corpus, with one statement per entry, a frozen-ID manifest instead of a second file, per-source rates, and `dbt` input shared with M22-01. |
| M20-10 | revise | Move the no-`.extends` check to the first ANSI-port ticket. Align the binder inputs with `des:124` (`DialectLabel`). Say where `LexicalConfig` and `Words` go for `parse`. Replace the `cargo tree` check. Make the three steps three commits. |
| M20-11 | merge | Merge with 12, then re-slice into three vertical "place + ANSI at it" tickets. Use a test-only separator instead of `GO`. Blocked by 16. |
| M20-12 | merge | As above. Add a Criterion margin to the done-when. |
| M20-13 | keep, do first | Add `not_checked.rs:93` to Touches. "Part" means the clause node's span. Run the invariant over every corpus permanently. Mark the interim lowering SCAFFOLD. |
| M20-14 | keep | Owns the `upstream_dialect` line. Counts in conventions.md, with a dated headline and a link elsewhere. |
| M20-15 | revise, do before 06 | Decide flat n-ary chains. Add a 10k-term `OR` test. Later walker tickets add the long-chain test. |
| M20-16 | revise | Blocks 11. Cite symbols, not line numbers. |
| M21-01 | revise | Fix "(05)" and the `[rules]` milestone. Defer `rayon`. |
| M21-02 | revise | Define the `-- chronicle:` directive grammar once. |
| M21-03 | revise | Blocked by M20-10. Create `BindingOptions` with searched schemas. Define `--project` without a description. Fix the docs reference to `chronicle-language`. |
| M21-04 | revise | Blocked by M21-03. |
| M22-01 | keep, start now | Make `__dbt_tmp` an explicit threat to claim 1. Its output feeds 08b. |
| M22-02 | revise | Blocked by M20-10. Name the `ObjectKey` home here. |
| M22-03 | split | 03a: cross-file binding and in-file order. 03b: temp tables and `CREATE OR REPLACE`. 03c: duplicates and D89, after 09a. |
| M22-04 | keep | none |
| M22-05 | revise | Blocked by 09a. Adds the alias-visibility option to `BindingOptions`. |
| M22-06 | keep | none |
| M22-07 | revise | Blocked by 08. Owns Postgres's view policy; M24-5 keeps materialised views only. |
| M22-08 | keep | Plain `*` only; view timing moves to 07. |
| M22-09 | split, move to right after 02 | 09a: `Certain<T>`, reasons, `Complete`/`AtLeast`, propagation, and the CLI's `Completeness::Complete` site. 09b: ranking and coverage. Provenance gets only the variants M22 can produce. |
| M22-10 | keep | none |
| M22-11 | defer | Becomes M24-3. Remove it from M22's done-when (spec:35) and Goal (spec:7). |
| M22-12 | revise | Runs right after 09a. Defer fix blocking to M26. |
| M22-13 | keep, last | none |
| M23 | revise | Fix the built-ins wording (D11, D23, spec:18). Ticket 5 needs a generation strategy from pinned `pg_proc`. |
| M24 | split | Move 8 and 10 (acceptances, baseline) to after M22-12. Ticket 3 absorbs M22-11. Ticket 5 covers materialised views only. |
| M25 | split | Bring `json` and `sarif` forward. |
| M26 | revise | Fix "standard". The guard gating moves to M20-03. |
| M27 | revise | Q1 research becomes ticket 1, or happens before M27. |
| M29 | revise | Fingerprints come before renames. |
| M30 | keep; placement is the user's call | none |
| M31 | split | Make the second dialect a separate effort, after M22. |
| later | revise | Add fuzzing and a libpg_query oracle. |

## 3. Findings the panel missed

1. **M21-03 collides with M20-10.** m20/10:17 keeps `default_schema` in `NameRules` "until M21-03 removes it", yet m21/03:5 is not blocked by 10, and m21/03:39 edits `chronicle-dialect` docs that 10 deletes. The reviewer's advice to run M21 alongside M20-10 (reviewer.md:245) would have both tickets editing the same field in different crates. M21-01 and 02 can run in parallel; M21-03 must follow 10.
2. **The binder-input contradiction is already resolved in `des:124`.** The panel argued over D21 and D90, but design.md already lists `&Words` and a display-only `DialectLabel`. Only D21, D90:53, 10:21 and the M22 spec lag behind it.
3. **The M20 Goal and slice contradict the new floor.** Spec:7 says "every Postgres construct parses and lowers", and spec:16 says "lowers any Postgres file", against the 95% floor at spec:20. 07's slice (m20/07:13) says "every Postgres construct in the Postgres corpus". Reword them to the floor.
4. **The lowering half of the gate can be passed by relabelling.** m20/07:18 counts "not lowered yet" as `DialectSyntax`, which fails the gate. m20/07:23 counts an *undeclared* construct as dialect-owned `NotChecked`, which passes. So a hook can pass spec:21 by emitting an undeclared `Extension` instead of saying "not lowered". State that an undeclared `Extension` counts as `DialectSyntax` for the gate, or report both counts in the Answer with a cap.
5. **The floor has no rule on how sources are mixed.** "At least three sources" (m20/08:20) lets one `pg_dump` provide 90% of the statements. The rate would then measure DDL boilerplate, not the dbt models that M22's done-when (M22 spec:32) is about. Keep 95% and 500, but report the rate per source, and cap any one source at half the frozen statements.
6. **The floor change put external research on the critical path to ANSI.** m20/12:5 blocks 12 on 08, and 08 now includes finding three licensed sources, running dbt and freezing. 12 needs only the accepted-lists, so split 08 (08a and 08b above).
7. **The frontier would start 06 before 15 decides the AST's chain shape.** m20/06 has no `Blocked by` line, and the frontier picks it by number (`issue-tracker.md:29`), ahead of 13, 14 and 15.
8. **The advocate misquotes 10:21** as "`&NameRules` and `&BindingOptions`" (advocate.md:253). The ticket says `&Words`.

## 4. Reviewer bias notes

- **Reviewer (balanced).** The most accurate of the three, with a structural bias toward re-slicing everything. Factual slips:
  - it says 07 and 08 block each other (reviewer.md:57); neither does;
  - it asks to block 08 on 09, which is already done (m22/08:5);
  - its "run M21 alongside M20-10" misses the `default_schema` collision.
  - Its severities are well calibrated.
- **Advocate.** It praises form and treats checks as strong without testing them:
  - it lists the vacuous `cargo tree` check as a strength (advocate.md:53);
  - it misquotes 10:21 (advocate.md:253);
  - it calls "04, 05, 06 and 08 run in parallel" pragmatic (advocate.md:269) without noticing 04 should wait for 10 or that the frontier would pick 06 early.
  - Its concessions are honest but understated: it calls everything local, not structural. Its parse-floor concession is stale.
- **Critic.** It found the most real defects, especially in dependencies, `pg_dump` and `BindingOptions`. It overreaches about a fifth of the time; points 19, 28, 31, 40, 50 and 64 are rejected:
  - it treats D14's endorsed planner support as a non-goal;
  - it proposes a structural fix that cannot exist;
  - it proposes a `frozen: false` marker that itself breaks D86.
  - Its severity inflation is mild: D29 is a wording problem, not High.

## 5. The nine criteria, for the ticket set as a whole

1. **Helping achieve the aims.** Strong in direction. The README aims (understand, bind, type, check) map onto M20 to M23 cleanly, and the new floor finally ties M20's exit to real SQL. Two weaknesses remain. The beachhead user (dbt on Postgres) is validated only at M22's end, and depends on an unrun research ticket. Aim 5 (cheap dialects) is not tested until M31.

2. **Usefulness.** Mixed. 13, 14, M21 and M22-05, 06 and 08 are directly felt by users. But the M20 critical path is five behaviour-neutral tickets before any Postgres gain. Adoption features (machine output, baseline, acceptances) sit four milestones after the first useful checks.

3. **Making sense.** Good at the level of each ticket; flawed across tickets:
   - a done-when that cannot pass (10:39);
   - unordered mutual dependencies (M22-07 and 08; 03 and 05 against 09; 11 against 16);
   - a goal that contradicts the floor (spec:7);
   - doc disagreements that are already resolved in design.md but not in the decisions.

   All of these can be fixed by editing text.

4. **Within reason for a solo developer.** This is the weakest criterion. 06, 07 (now sized by `pg_dump`), 12, M22-03 and M22-09 are each multi-week, and about 60 more titled tickets follow. Splitting them and deferring premature work (mapped spans, `Display`, the operator tree, fix blocking, provenance variants) are the main levers. Re-grooming must also stop; the ticket set has been re-planned three times in two days.

5. **Flexibility rather than lock-in.** Mostly good: closed TOML keys, research tickets, "vocabulary grows by real cases", and title-only later specs. The lock-ins all come from designing before a consumer exists: mapped-span shape, relation-`Extension` declaration content, operator-tree CTE equality, AST `Display` semantics, and the chain shape if 06 goes before 15.

6. **Best architectural practice.** Strong. D90's split by reader, the code-or-declaration rule and one-registration-per-construct are sound and well argued. The remaining gaps are small and textual: where `parse` gets its lexical config, and how built-ins relate to D29.

7. **Leading to clean code.** Strong. Delete-as-you-go is part of the done-when, typed errors are tested by variant, and scaffolds are marked. The risks are horizontal tickets (11) that build abstractions before their users, and interim code (13) without its marker.

8. **DRY where it should be.** Good in design: one source set, one checks mechanism, one `DialectError`, one depth rule. Duplicated in planning: `upstream_dialect` in 08 and 14, view policies in M22-07 and M24, the operator tree in M22-11 and M24-3, dbt builds in 08 and M22-01, counts in three documents, and directives with no shared grammar. Each needs one owner.

9. **Pragmatism.** Moderate. The tracer pattern, research-first and ratchets are pragmatic. The behaviour-neutral chain before user value, the `GO` test, `rayon` with no measurement and fix blocking with no fixes are not. Starting statement-level Postgres hooks right after 10 is the single most pragmatic change available.

## 6. The 12 most important changes, ranked

1. **Split M20-07** into four tickets:
   - **07a:** `LowerHook`, `Lowering`, one registration, and statement-`Extension` declarations (effects only), with Snowflake `QUALIFY` as the tracer.
   - **07b:** Postgres *statement-level* syntax hooks driven by the frozen corpus (`SET`, `set_config`, sequences, `ALTER … OWNER TO`, `ADD CONSTRAINT`, `CREATE INDEX`, `COMMENT ON`, `GRANT`, `CREATE FUNCTION`). Blocked by 10 and 16 only.
   - **07c:** clause and expression hooks (`::`, `ILIKE`, `DISTINCT ON`, `RETURNING`, `ON CONFLICT`, subscripts), after the ANSI port and 03.
   - **07d:** lowering for 07b and 07c, plus the floor's Answer.

   Defer relation-`Extension` declaration content to M22, and `@stage` to later. State that an undeclared `Extension` counts against the "no `DialectSyntax`" gate.
2. **Split M20-08:**
   - **08a:** accepted-lists, Postgres via the Postgres dialect, the Snowflake merge. 12 is blocked only on 08a.
   - **08b:** the frozen corpus:
     - one statement per entry, split at freeze by a method independent of Chronicle;
     - a frozen-ID manifest (`postgres.frozen-m20.txt`) in the one `postgres.jsonl`, replacing "a separate file" (D86);
     - per-source rates reported, with no source over half the statements;
     - dbt input taken from M22-01's build.
3. **Run M22-01 now**, before 08b freezes. Add "`__dbt_tmp` intermediate relations" as a named threat to D58's claim 1, and mark D58 provisional until the Answer.
4. **Split M20-06** into 06a (query core, expressions, `Wildcard`, written equality, `Visit` and `VisitMut`), 06b (DML, DDL, constraints, effects, access, comment, and the `QUALIFY` and `LATERAL` shapes) and 06c (`Display`), deferred until a printing-part decision. Remove "`Display`" and "any Postgres file" from spec:16. Block 06a on 15.
5. **Decide M20-15's rule in the ticket:** flat n-ary nodes for same-level, left-associative chains; `MAX_DEPTH` for real nesting; iterative CST printing as a backstop. Add "a 10,000-term `OR` chain parses and lowers". Record the rule in `des` so every later walker ticket inherits a long-chain test.
6. **Replace 11 and 12 with three vertical tickets**: statement and query term, expressions, and `FROM` and joins. Each adds its places, ports ANSI at them and moves their tests. The first takes 10's no-`.extends` check. 16 blocks the first. Add a Criterion margin. Use a test-only separator instead of `GO`.
7. **Fix M20-10's text:**
   - move the no-base check out;
   - make the binder and catalog take `&NameRules`, `&Words`, `&BindingOptions` and `DialectLabel`, per `des:124`, and copy that wording into D21, D90:53 and the M22 spec `:43`;
   - say how `parse` gets `LexicalConfig` and `Words`;
   - replace the `cargo tree` check with "no crate below authoring has authoring or dialects in its normal tree".
8. **Re-order M22 and fix its blockers.** Order: 02 (blocked by M20-10) → 09a → 12 (without fix blocking) → 03a and 05 → 06 → 08 → 07 (blocked by 08) → 04 → 10 → 03b and 03c → 09b → 13. Move M22-11 to M24-3, and remove the operator tree from M22's Goal and done-when. 09a names `chronicle-cli/src/lib.rs:175`.
9. **Fix M21's order and semantics:**
   - M21-03 is blocked by M20-10, creates `BindingOptions` with searched schemas (edit 10:29), and defines `--project` with no `chronicle.toml`: add `--search-path`, or a stated rule for same-run unqualified names;
   - M21-04 is blocked by M21-03;
   - M21-02 defines the one `-- chronicle:` directive grammar.
10. **Split M20-05.** Keep the source set; move mapped spans to M27-03, and remove spec:26 and roadmap.md:52's mapped-span claim.
11. **Fix the small defects in one pass:**
    - stale references: m21/01:51 and :52, m21/03:39, M26:23, 16's line numbers;
    - M20 spec:7 to match the floor;
    - 13 gets `not_checked.rs:93`, the clause-span definition of "part", the SCAFFOLD marker and a permanent invariant;
    - 14 owns `upstream_dialect` (remove it from 08:19), with counts only in conventions.md;
    - 04 is blocked by 10;
    - 03 takes the `IF EXISTS` gating from M26;
    - D11, D23, 07:20 and M23:18 say built-ins resolve from declarations and the catalog mirrors them;
    - M27's Q1 becomes ticket 1; M29's fingerprints come before renames;
    - encode priority so the frontier picks 13, 14 and 15 first, and give 05 and 06 `Blocked by` lines.
12. **Add the missing tickets and moves:**
    - M20 Q2 (the lexical reference);
    - a consistency pass: 3 `#[non_exhaustive]` enums and `Expectation::Named`, with a CI grep;
    - fuzzing and a libpg_query oracle in `later`;
    - `json`, `sarif`, acceptances and the baseline pulled to just after M22-12;
    - a "choose and parse a second dialect" effort split from M31 and placed after M22;
    - then freeze the M20 to M22 tickets, re-grooming only on a failed done-when (add this to D69).

## 7. Overall verdict

The ticket set is well made in form: every ticket has a goal, a slice, a testable done-when and cited decisions. The new 95% floor on 500 or more frozen statements fixes the previous panel's main finding. The defects are in shape and order, and every one can be fixed by editing text:

- 06 and 07 are milestones, and 07 grew sharply once `pg_dump` entered the corpus;
- Postgres value waits behind five neutral tickets, although statement-level hooks could start right after 10;
- the floor needs a clearer unit, source mix and file rule;
- M22's blockers are wrong in four places;
- several tickets design for consumers that are months away.

D58 rests on unrun dbt research that is likely to bite. None of this needs a new decision. Re-slice, re-order and fix the text, then stop grooming and build.
