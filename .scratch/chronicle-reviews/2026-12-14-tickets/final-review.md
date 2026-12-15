# Final review of the judge's verdict on Chronicle's tickets

Paths are relative to `/Users/abuadan/Github/monorepo/`. `m20/NN` means `.scratch/chronicle-m20-base/issues/NN-*.md`, and the same pattern holds for m21 and m22. `dec` is `rust/crates/chronicle/decisions.md`. I checked everything read-only against the current working tree.

## 1. Validation status

**VALIDATED WITH CORRECTIONS.**

- Almost every finding the judge upheld is real, and its line citations hold.
- Its rejections are sound.
- It has some factual slips (section 3).
- One recommended fix contradicts D90.
- Its "top 12" adds far more re-grooming than its own "freeze M20" advice allows.
- Several of its findings are now fixed by the user's edits. Others are only partly fixed, and one (`BindingOptions`) is still open and now sits in a new place.

## 2. Rulings checked

| # | Ruling (judge) | Status now | Evidence / note |
|---|---|---|---|
| 1 | M20-10's "no `.extends` parses no query" check cannot pass | **PARTLY FIXED** | The done-when moved to m20/12:28, and m20/10:39 now checks the dialect's parts. m20/10:20 explains why. **But the Slice at m20/10:13 still says "a dialect built with no base parses only what it declares"**, which contradicts m20/10:20 ("still parses a query until then"). |
| 2 | `cargo tree` check on views is vacuous | **ALREADY FIXED** | m20/10:37: "normal dependencies are `chronicle-language`, `chronicle-syntax` and `chronicle-types` only". This is better than the judge's wording, because today views depend on `chronicle-dialect` (`chronicle-views/Cargo.toml:7`), so the check measures progress. |
| 3, 4 | Binder inputs disagree; the name label defeats D21 | **ALREADY FIXED** | dec:32 (D21), dec:53 and :57 (D90), design.md:124 and M22 spec:43 all agree. m20/10:21 gives `&NameRules`, `&Words` and `DialectLabel` without `&BindingOptions`, which is consistent with m20/10:29. |
| 5 | M22-07 and 08 have no order | **ALREADY FIXED** | m22/07:5 is blocked by 08. m22/07:26 owns re-expansion, and m22/08:20 defers to it. |
| 6 | M22-03 and 05 need 09 | **ALREADY FIXED** | m22/03:5 and m22/05:5. |
| 7 | M22-02 needs M20-10 | **ALREADY FIXED** | m22/02:5. |
| 8 | `BindingOptions` has no owner, and M21-03 builds its first option | **STILL OPEN (sharper)** | The M22 spec at :43 now says `BindingOptions` "starts with… searched schemas (D50)" in M22, and m20/10:29 says it "arrives… in M22". Yet m21/03:20 declares always-searched schemas, and m21/03:30 tests one. The judge's fix (M21-03 creates it) is still the right one. |
| 11 | M20-06 is a milestone (High) | Confirmed, open | m20/06:16-22. `Statement` has 4 variants (`chronicle-ast/src/lib.rs:99-108`). |
| 14, 15 | 07 is unsized and hides new parsing (High) | Confirmed, open | m20/07:13, :22, :29-30, and m20/08:20 (`pg_dump`). |
| 16 | Postgres value sits behind a chain of behaviour-neutral tickets (High) | **Confirmed, corrected** | See error 3: the early, statement-level set is smaller than the judge claims. |
| 21 | D58 and `__dbt_tmp` (Medium-High) | Confirmed as unverifiable, open | m22/01:24 lists `__dbt_tmp` only as a source of false findings. m22/01's done-when already makes D58 confirm-or-propose, so "mark D58 provisional" is extra process. |
| 22 | M20-15 leaves the depth rule open (Medium-High) | Confirmed, open | m20/15:18. `MAX_DEPTH` is at `parser.rs:42`. |
| 41 | `--project` with no `chronicle.toml` is undefined (Medium-High) | Confirmed, open | M21 spec:27 against m21/03:18 and :28. |
| 19, 28, 31, 40, 42, 50, 64 | REJECTED | **All confirmed** | 31: `lower.rs:449-458` skips recorded ranges. 40: `chronicle-ast/Cargo.toml:8` already depends on the parser. 42: m21/03:30 already scopes the test. 64: m20/12:27 is paired with :26, and m21/03:31 with :27-30. |
| 19 | Upstream-rate floor | Confirmed | Still at M20 spec:20 and m20/07:31. It is not part of the user's 95%/500 choice, so it stays. |
| Sev. adj. 2, 4, 5, 7, 12, 26, 30, 32, 38, 43, 44, 46, 48, 49, 55, 56, 59, 60, 63 | UPHELD-ADJUSTED | Confirmed | One exception: the severity of 63 (Medium) sits oddly next to a top-12 list that re-grooms about 15 tickets. |
| Missed 1 | M21-03 collides with M20-10 | Confirmed, open | m21/03:5 is still blocked only by m21/02, and m21/03:39 still edits `chronicle-dialect` docs. |
| Missed 2 | des:124 already reconciled the inputs | Now moot (fixed) | |
| Missed 3 | Goal and slice contradict the floor | Confirmed, open | M20 spec:7, :12 and :16, and m20/07:13. |
| Missed 4 | Undeclared `Extension` relabelling | **Corrected** | The gap is real, but its first fix contradicts D90 (error 4). |
| Missed 5 | Source mix | Confirmed in part | Reporting the rate per source is cheap. The "half the statements" cap is a new constraint on the user's floor, so it is optional. |
| Missed 6 | 12 waits on external research through 08 | Confirmed, open | m20/12:5 is blocked by 08, and m20/08:20 holds the frozen corpus. |
| Missed 7 | The frontier picks 06 early | Confirmed, open | m20/06 has no `Blocked by` line. |
| Missed 8 | The advocate misquote | Moot | |
| Choice: 11 and 12 become 3 vertical tickets | Sound but **optional** | This is a costly re-groom of 11, 12, 03, 16 and the spec. The essential part is only "16 blocks 11" and dropping `GO`. |
| Choice: 16 blocks 11 | Confirmed | m20/16:13 names 11, and m20/11:27 tests progress at every place. m20/11:5 is still blocked only by 10. |
| Choice: 08 becomes 08a and 08b | Confirmed, with a naming correction | See error 7. |
| Choice: frozen-ID manifest against a separate file | Confirmed as D86-compatible (dec:153) | A simpler alternative: `postgres.jsonl` takes no additions until M20 closes, so no manifest is needed. |
| Choice: M21-03 creates `BindingOptions` | Confirmed | It is required by m21/03:30. It now also needs edits to m20/10:29 and the M22 spec at :43. |
| 10 | Stale references | Open | m21/01:51 "(05)" and :52 `[rules]`; m21/03:39; M26 spec:23 "`standard`"; m20/16:11-13. |
| 12, 47, 51 | `Display`; operator tree to M24; fix blocking | Open | m20/06:22 and M20 spec:16; M22 spec:7 and :35; m22/12:20 and :33. |
| 13, 36 | 06 and 04 blockers | Open | m20/06 has no `Blocked by` line; m20/04:5 is still blocked only by 01. |
| 17, 18, 20, 33 | Frozen corpus file, unit, dbt source, `upstream_dialect` | Open | m20/08:19-21; m20/14:17. |
| 29 | `not_checked.rs:93` | Open | It asserts `"M7-04"`, and m20/13's Touches don't name the file. |

## 3. Errors in the judge's verdict

1. **Wrong count of `#[non_exhaustive]` uses** (ruling 61 and change 12). There are 11 attributes in 4 files, not 3 enums:
   - `chronicle-dialect/src/spec.rs` has 7, at :435, :458, :473, :1010, :1025 and :1035;
   - `chronicle-dialect/src/type_catalog.rs:30` has 1;
   - the judge's three are the rest.

   Most of them are in code that 10 and 03 delete. Scope any clean-up after 10, rather than as a standalone ticket with a new CI grep. R13 (`conventions.md:63`) already states the rule.
2. **07b's blockers omit the frozen corpus.** 07b is "driven by the frozen corpus", but the judge has it "blocked by 10 and 16 only" (judge.md:185). m20/08:20 requires the corpus frozen before 07 starts.
3. **07b's statement list is partly wrong.**
   - `set_config` arrives in `pg_dump` output as `SELECT pg_catalog.set_config(...)`, a function call in a query, not a statement hook.
   - `ALTER TABLE ONLY … ADD CONSTRAINT` and `… OWNER TO` extend the core `ALTER TABLE` form in `chronicle-dialect/src/spec.rs` (`core_statements`, from :658). A hook sharing first words with a core form goes through the combined `choose` at `chronicle-parser/src/grammar/engine.rs:150-168`, which 02 never tested: `PRAGMA` has a unique first word.

   So "statement-level hooks carry most of the floor" (ruling 16) is overstated. The early set is statements with new first words (`SET`, `CREATE SEQUENCE`, `CREATE INDEX`, `CREATE FUNCTION`, `COMMENT ON`, `GRANT`). Each that overlaps a core prefix needs a dispatch test.
4. **Missed-finding 4's first fix contradicts D90.** "An undeclared `Extension` counts as `DialectSyntax`" conflicts with dec:54 ("what a declaration cannot say is `Unknown(NotChecked)`, owned by the dialect and counted") and with m20/07:33. Only the judge's second option stands: m20/07:30 already records the `NotChecked` count, so require it per owner and construct in the Answer.
5. **Change 5's "10,000-term `OR` test" is redundant.** m20/15:25 already requires 200,000-term chains of `AND` and `+`.
6. **The overall verdict contradicts itself.** It says "None of this needs a new decision" (judge.md:240), yet the changes ask for:
   - a chain-shape rule recorded in design.md;
   - a printing-part decision;
   - marking D58 provisional;
   - an amendment to D69.
7. **The letter-suffix tickets (07a-d, 08a/b, 06a-c, 03a-c, 09a/b, 05a/b) don't fit the tracker.** Files are `NN-slug` (`docs/agents/issue-tracker.md:25`), and the frontier is "first by number" (:28). New tickets should take the next numbers (M20-17 and up) with `Blocked by` lines.
8. **There is a tension between change 3 and missed finding 6.** Feeding 08b from M22-01 puts the dbt research back on the path to 07, which is the problem missed finding 6 raised. Either accept it explicitly, or let the frozen corpus use any compiled public dbt project and have M22-01 reuse it.
9. **The judge adds process.** The top 12 splits about 9 tickets into about 20, adds 5 tickets or moves, and amends D69, while ruling 63 says grooming outpaces code. Only the splits on the M20 exit path (06, 07, 08) are needed now. The rest can be split when each ticket is claimed.

## 4. Ticket changes still to make

Most of these are text and `Blocked by` edits. Each is one sitting.

### Essential

1. **M20-10 text.**
   - Slice m20/10:13: replace "a dialect built with no base parses only what it declares" with "a dialect built with no base has none of ANSI's parts".
   - Touches m20/10:18: state how `parse(source, &syntax)` gets `LexicalConfig` and `Words`, either held by `Syntax` or passed in. Mirror the answer in D90 (dec:53).
2. **The `BindingOptions` owner.**
   - m21/03:20: M21-03 creates `BindingOptions` in `chronicle-language` with the always-searched schemas (D50), validated at build.
   - m20/10:29: "created by M21-03".
   - M22 spec:43: "starts with searched schemas from M21-03; M22-05 adds alias visibility and ordinals".
3. **M21 order.**
   - m21/03:5: add `chronicle-m20-base/10`.
   - m21/04:5: add `chronicle-m21-project/03`.
   - m21/03:39: change `chronicle-dialect` to `chronicle-language`.
4. **M21 `--project` with no `chronicle.toml`.** In m21/03 and M21 spec:27, state the rule. For example, "with no description, names created in the same run are found unqualified; others are `Unknown(NoSource)`", or add `--search-path`. Add the README demo query as a test.
5. **M20 blockers.**
   - m20/04: blocked by 10.
   - m20/06: blocked by 15, and note that its no-panic check needs 08.
   - m20/11: blocked by 16 (and fix spec:30 to match).
   - Give m20/05 a `Blocked by` line. Fill or remove the empty lines in m20/13, 14 and 15.
6. **M20-15 decides its rule.** In m20/15:18, choose flat n-ary nodes for same-level, left-associative chains, keep `MAX_DEPTH` for real nesting, and record the rule in design.md.
7. **Split M20-06.**
   - 06 keeps the query core, expressions, operator identity, `Wildcard`, written equality, `Visit` and `VisitMut`.
   - A new M20-17 takes DML, DDL, constraints, effects, `GRANT`, `COMMENT`, and the `QUALIFY` and `LATERAL` shapes.
   - Move `Display` to `chronicle-later` (m20/06:22, :35; spec:16).
   - Drop `PIVOT`, `UNPIVOT` and path access until a dialect lowers them.
8. **Split M20-07** into new numbers:
   - the `LowerHook` and `Lowering` mechanism, plus statement-effect declarations, with Snowflake `QUALIFY` as the tracer;
   - Postgres hooks for statements with new first words (blocked by 10, 16 and the frozen-corpus ticket), with a dispatch test for each that shares a prefix with a core form;
   - Postgres clause, expression and `ALTER TABLE` extensions (after 03);
   - lowering, plus the floor Answer, with the `NotChecked` count per owner and construct.

   Defer `@stage` and relation-`Extension` content.
9. **Take the frozen corpus out of M20-08** into its own new ticket, so 12 waits only on the accepted-lists. In it:
   - one statement per entry, split by a method independent of Chronicle and recorded;
   - replace "a separate file" (m20/08:20) with either "no additions to `postgres.jsonl` until M20 closes" or a generated frozen-ID list (D86);
   - report the rate per source.
10. **Reword M20 to the floor:** spec:7 ("every Postgres construct"), :12 and :16, and m20/07:13.
11. **M22-01:** name `__dbt_tmp` relations under claim 1 (m22/01:15). Start it now; it is already on the frontier.
12. **One small pass:**
    - m20/14 owns `upstream_dialect`, so delete m20/08:19;
    - add `chronicle-binder/src/not_checked.rs:93` to m20/13's Touches;
    - m21/01:51 "(05)" becomes M22-13, and :52's `[rules]` points to M22-12;
    - M26 spec:23: change `standard` to `ansi`;
    - m20/16:11-13: cite symbols, not line numbers.

### Optional (do when the ticket is claimed, or skip)

13. Move M22-11 to M24-3, and remove it from M22 spec:7 and :35.
14. Defer fix blocking in M22-12 (:20, :33) to M26.
15. Trim M22-09's provenance to the variants M22 produces.
16. Split M22-03 when claimed.
17. Move mapped spans from M20-05 and spec:26 to M27-03.
18. Replace 11 and 12 with vertical tickets. At minimum, replace the `GO` test at m20/11:28 with a test-only separator.
19. In m21/01:37, defer `rayon`. In M21-02, define one `-- chronicle:` directive grammar.
20. Move the `IF EXISTS` gating from M26 to M20-03, with a "valid in postgres" hint.
21. Wording fixes:
    - D11, D23 and D50 say built-ins are declarations that the catalog mirrors;
    - M27's Q1 becomes ticket 1;
    - M29 puts fingerprints before renames.
22. Roadmap moves:
    - choose the second dialect after M22;
    - bring `json`, `sarif`, acceptances and the baseline in after M22-12;
    - add fuzzing and a libpg_query oracle to `later`;
    - add a ticket for Q2.

Do not amend D69. Stop grooming after items 1-12.

## 5. Final statement

The judge's verdict stands with corrections:

- Its findings are well evidenced.
- Its rejections are right.
- Its contested choices hold: M21-03 creates `BindingOptions`, 16 blocks 11, the frozen corpus is split from 08, and the corpus file rule fits D86.
- The user's edits fully fixed the binder inputs, the M22-07/08 order, the M22 blockers on 09 and M20-10, and the views dependency check.

Two items are not done:

- M20-10's Slice still claims a base-less dialect parses only what it declares.
- The `BindingOptions` owner is still contradictory, now between M21-03 and the M22 spec.

The judge's factual slips:

- It miscounts `#[non_exhaustive]` uses.
- It omits the frozen corpus from 07b's blockers.
- It lists `set_config` and `ALTER TABLE` forms as new statement hooks.
- It proposes one fix that contradicts D90.
- It contradicts itself on "no new decision".

Its main weakness is process: its top 12 re-grooms about 20 tickets while ruling that grooming outpaces code. The lean path is the 12 essential edits above, almost all text and `Blocked by` lines plus three splits on the M20 exit path (06, 07, 08). Then freeze the M20 to M22 tickets and build, starting with M20-10, 13, 14, 15 and M22-01.
