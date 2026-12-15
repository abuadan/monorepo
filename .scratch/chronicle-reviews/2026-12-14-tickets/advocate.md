# Advocate: the case for Chronicle's tickets

Paths: tickets are relative to `/Users/abuadan/Github/monorepo/.scratch/`, and docs to `rust/crates/chronicle/`. I worked read-only.

**Tags:**

- **[V-code]**: I checked the claim against source.
- **[V-doc]**: I checked it against the docs or tickets.
- **[Inf]**: inferred.

## Summary

The ticket set has three clear strengths:

- **It is disciplined.** Every full ticket uses one template:
  - Goal citing D-numbers
  - a Slice a user can run
  - Touches
  - Done when, tests first
  - Out of scope
  - Docs
- **It is honest about the current state.** The four review-driven tickets (M20-13 to 16) cite the defects at line level, and the line numbers are correct.
- **It is built to change direction cheaply.** Later milestones are titles only. Assumptions get research tickets. Extension points start minimal and grow "by real cases".

There are real weaknesses, listed at the end. They are local (stale cross-references, size of M20-06 and M20-10, no parse-rate floor), not structural.

---

## M20 Base foundations (16 tickets: 3 resolved, 13 open)

### Strongest tickets

**M20-13 "Count every clause lowering drops as not checked".** This is the best ticket in the set; see the ranking below.

- It turns a verified false claim into a one-command slice (13:13) and two generated invariants (13:31-32).
- It deliberately does **not** pre-empt M20-06. It is interim honesty: "06 gives each clause its place … This ticket only makes the count honest until then" (13:24).
- Its defect citation is correct [V-code]. `lower_select` (chronicle-ast/src/lower.rs:408-433) lowers only `from_clause()` and `unconsumed_subqueries`. Nothing reads the select list or WHERE.
- The fix reuses an existing pattern instead of inventing one: `ColumnExpression` at lower.rs:283-331 [V-code]. It also prefers a CST walk "so a clause added later cannot be forgotten" (13:25). That is a structural guard, not a patch.
- It also clears the dead milestone strings out of user-visible messages (13:19). They are real: chronicle-binder/src/not_checked.rs:17-45 says "planned in M7-04" [V-code].

**M20-16 "Harden the hook API".**

- Each of its four bugs is cited to the line, and the citations are correct [V-code]:
  - hook.rs:130-134 "Nothing happens at the end of input";
  - parser.rs:214-218 `if let Some(token)`;
  - hook.rs:226-228 `unwrap_or(SyntaxKind::Error)`.
- The slice is the exact loop a careless author would write: `while !p.at(")") { p.bump()?; }` (16:18).
- It prefers making misuse impossible over detecting it. On `node::<H>()` it says "prefer making it impossible: … `p.node_self()`" (16:24).
- Done-when includes "design.md's guarantees paragraph claims only what these tests show" (16:40). The docs are held to the tests.
- It is blocked by 10 so that "the code is changed once" (16:30). That avoids editing hook.rs and then moving it.

**M20-10 "Split the dialect layer".**

- It fixes a real dependency inversion that the M20-02 tracer surfaced: `HookEngine`, `hook::run` and `ErrorId` were forced public (10:9; 09:14).
- Its done-when is mechanically checkable [V-doc]:
  - the types no longer exist (10:36);
  - `cargo tree -e normal -p chronicle-views` lists no `chronicle-parser` (10:37);
  - per-type validation tests (R5, 10:38);
  - a no-base dialect parses nothing (10:39);
  - one `DialectError` tested by variant (10:40);
  - "every other test unchanged" (10:41).
- It is pragmatic about size. Its plan is "Large but mechanical: do it in steps that each leave every test passing" (10:28).
- It refuses speculative scope: "`BindingOptions` is not created here: it arrives with its first option in M22" (10:29).
- The previous panel's top urgent item (D90 binder/catalog vs authoring) is now **resolved** in the docs [V-doc]:
  - design.md:124 "`chronicle-binder` and `chronicle-catalog` sit above authoring … take only the parts they read";
  - design.md:170;
  - ticket 10:22 "The binder and catalog sit above authoring (D90)";
  - M20 spec.md:22.

**M20-02 tracer (resolved).** This is a model tracer.

- It proved the API on one construct before porting everything (02:9).
- Its engine guarantees were tested with test hooks. I counted 9 `#[test]` in chronicle-parser/src/hook_tests.rs and 8 in chronicle-dialect/src/hook_tests.rs [V-code]. The test names state the guarantees, for example `events_balance_whatever_a_hook_does` and `a_hook_error_for_a_missing_token_is_zero_width_after_the_last_significant_token`.
- Its Answer records a behaviour change honestly (02:45). It records that its placement was superseded rather than reopening the ticket (02:47).
- This is the tracer working as intended: it found the layering flaw that 09 then groomed.

**M20-09 grilling (resolved).**

- It asks questions one at a time. Each option has a For/Against table, for example Q3b and Q3c (09:155-175). Each answer is dated.
- It includes prior art: sqlparser-rs, sqlglot and DataFusion (09:20).
- It produced a single architectural rule that is easy to apply: "code only if every type in the signature sits at or below authoring" (09:130-134; design.md:210).
- It specified its own ticket impact (09:380-451). It kept ticket numbers stable "so citations stay valid" (09:417).

**M20-08, 12 and 14: the regression net for refactoring.**

- **08** turns the Postgres corpus into accepted-lists that fail both on regressions and on unrecorded gains (08:18).
- **12** (ANSI as a dialect) is blocked on 08 (12:5), so the biggest behaviour-neutral move is guarded by a ratchet before it starts. Its done-when is "every corpus accepted-list (08) is unchanged" plus "no `Keyword` variant named in `chronicle-parser`'s non-test code" (12:26-27). That makes "the engine holds no SQL words" (D73) checkable.
- **14** carves out the one line of 08 that the README numbers need (14:17). The cited gap is real [V-code]: `upstream_dialect` maps only `"snowflake"` (chronicle-benchmark/src/lib.rs:63-68), and README.md:27 still says "The parser half is complete".

**M20-15 "No stack overflow".**

- Its scope is principled: it finds every depth recursion and has the author "choose one rule for every layer and record it in design.md" (15:18). It does not patch only `--compile`.
- It correctly explains why the existing `MAX_DEPTH` (parser.rs:42, 256 [V-code]) does not cover left-associative chains (15:9).
- Its done-when is concrete: 200k-term chains for four operators, every mode and every layer, on the default test-thread stack (15:25).

### Weak spots in M20 (conceded)

- **No parse-rate floor.** 14:29 explicitly leaves the M20 exit's parse-rate floor out of scope, and 07's "Postgres corpus" is one that 08 grows (08:20). The milestone exit can therefore still be met by choosing the corpus.
- **06 is very large** (06:16-22). It covers every core construct, DML, DDL, effects, written equality, `Visit`, `VisitMut` and `Display`.
- **Most open M20 work changes no behaviour.** 10, 11 and 12 say results are unchanged (10:41, 11:30, 12:26) before 07 makes Postgres useful.

---

## M21 Project description (4 tickets)

**M21-01 `chronicle.toml` tracer.**

- It builds the thinnest path: one environment, one engine, one rule. "Every later M21 ticket widens it" (01:9).
- Its done-when is user-shaped:
  - findings equal per-file `--project` "for any file order" (01:44);
  - a misspelt key gets an error at its line with "did you mean" (01:45);
  - an unknown dialect lists the alternatives (01:46);
  - "no `chronicle.toml`" says where it looked (01:47).
- It has safety built in: unknown keys are errors, and a `password`-like key is an error (01:35-36). Keys from later milestones "read as errors until the milestone that uses them adds them" (01:52). That keeps the format closed until each part is real.
- It respects governance:
  - dependencies already approved (D52, D84; conventions.md "Dependencies need approval");
  - "a row in design.md's crate map first (D27)" (01:38).

**M21-03 "Layered resolution context; no default schemas".**

- It is the clearest **delete-as-you-go** ticket:
  - it names exactly what is removed (`default_schema`, `Qualifier::SessionDefault`, the `SessionCatalog`/`SessionSchema` unknowns; 03:19);
  - its done-when is `grep -rn default_schema rust/crates` finds nothing (03:31).
- It records which layer filled each level "for explain" (03:21). That data feeds M30 hover (M30 spec done-when) without rework [Inf].

**M21-02 and M21-04.**

- Their edge cases are well chosen:
  - two equally specific rules is an error naming both (02:18);
  - the header is read "before a dialect is chosen" with a fixed syntax (02:19);
  - an unmatched file gives one finding per file, not per name (02:20);
  - `--env prdo` suggests `prod` (04:26).
- 04 adds the environment field now "for M25's formats and M29's comparisons" (04:19). This is a cheap hook for planned consumers, not speculative machinery.

**Weak spot.** M21-01:51 still lists "upstream projects (05)" as out of scope. That ticket moved to M22-13 (M21 spec:26). It is a stale cross-reference [V-doc].

---

## M22 Binding a project (13 tickets)

**M22-01 research on dbt `target/run/`.**

- It does the de-risking first. M22's done-when depends on dbt, so "this comes first" (01:8).
- It names three falsifiable claims (01:14-16).
- It protects the decision record: "D58 and D67 confirmed, or a proposed change put to the user before decisions.md changes" (01:30).
- The fixture it produces becomes the milestone's acceptance test, with its licence checked (01:31).

**M22-02 "Binding reads only semantic models".**

- It is a direction-reversing refactor with a user-invisible slice: "existing binder and CLI tests pass with no change to their expected output" (02:27).
- It has a mechanical structural check: `cargo tree -p chronicle-binder` shows no `chronicle-catalog` (02:28).
- An unresolved name "is never dropped" (02:18). This keeps R15 consistent across layers.

**M22-03 "Project files in any order".**

- It encodes D34, D79 and D89 as concrete paired tests:
  - both file orders (03:29);
  - "defined twice" for identical and for different definitions (03:30);
  - `DROP … IF EXISTS; CREATE` in one file is clean, while `ALTER` in another file is a finding and its column is not visible (03:31).
- These are the cases that make a cross-file checker trustworthy.

**M22-09 "Certainty core".**

- It names the API requirement that makes certainty enforceable rather than advisory: "`#[must_use]`, no shortcut that reads it as known; R13" (09:17).
- Its tests target cascade control: "the summary counts one root, not every dependent" (09:31).
- It handles `NotChecked` "by construct, never one note per part" (09:23).

**M22-12 "Checks mechanism".**

- There is one mechanism for the CLI, the language server and CI (12:9). Lint plugs in later through public API (M26 done-when 15: "with no lint-specific code path").
- Its done-when tests the ordering semantics exactly: `--allow X --deny X` vs the reverse (12:31), and TOML overridden by the CLI (12:32).
- A suppressed finding "stays in the model" (12:28). Suppression is presentation, not loss of facts.

**M22-13 upstream projects.**

- It was moved from M21 with a stated dependency reason: it "needs cross-file binding (03), and `DependsOn` roots need the certainty core (09)" (13:31).
- The plan corrects its own sequencing on evidence.

**Weak spots.**

- M22's order note (spec:40) says "12 can start after 02", but 12 is also blocked by M21-01 (12:5). The note is minor and incomplete.
- 05's done-when relies on 09's states (05:31) while 05 is blocked only by 02. That is a latent ordering wrinkle.

---

## M23 to M31 and Later (specs with titles only)

**The deferral is deliberate.** "M20 to M22 have full tickets; M23 to M31 have a spec and ticket titles, written in full when they come up (D69)" (roadmap.md). Detail is not spent on work that the earlier milestones will reshape. The D90 groom already showed that reshaping happens: it rewrote 03 and 07 and added 10 to 12.

**Even the title-only specs carry:**

- a user-visible "What a user can do";
- a done-when;
- notes that fix the placement decisions so they are not re-litigated. For example, M23:27 fixes the signature type in `chronicle-types`, return types as rule kinds or `Result<DataType, Undetermined>`, and "a type's behaviour is code, its existence declared".

**Unknowns get research tickets before commitment:**

- M26-6 (unenforced keys);
- M27-6 (dump as baseline, Q1, with "Q1 decided before this milestone starts", M27:26);
- M30-1 (how to build the language server);
- M31-1 (choose the second dialect, Q4).

**DRY across milestones:**

- M25 "Build identity is defined here once and reused by state files (M29)" (M25:27).
- M30 "uses the checks mechanism and settings of the CLI, with no separate code path" and "editor buffers … are a source set (D38)" (M30:15-16). Both reuse M22-12 and M20-05.
- M31's SQL-in-strings reuses mapped spans as embedded sources (M31:16), which M20-05 built.
- M24 notes that the operator tree (M22-11) replaces the old relational IR (M24:25). Two IRs were consolidated into one.

**Safety constraints carry into far milestones:**

- M28 `chronicle-connect` "refuses any statement whose effect is a write" (M28:20);
- the property cache is never committed when sensitive (M28:23).

**Weak spots.**

- M26:23 still says "`standard` and `postgres` alike", a stale dialect name.
- A second full dialect does not arrive until M31. That is a strategic risk the specs acknowledge but do not reduce.

---

## Cross-ticket strengths

1. **Tracer slices first.**
   - M20-02 (one hook construct before porting all);
   - M21-01 (one env, engine and rule);
   - M27-1 "Ordered replay tracer: the 001/002/007 fixture end to end";
   - M20-11's slice adds one test hook at every place (11:13).

   The M20-02 tracer demonstrably paid off: it exposed the layering flaw (09:14-18) before 03 ported every rule onto a wrong placement.

2. **Tests-first, mechanically checkable done-when.**
   - Every full task ticket has "Tests first (conventions.md)" (conventions.md:7).
   - Several done-whens are grep or `cargo tree` checks rather than prose:
     - 01:26 (`grep -rnw standard`);
     - 10:37 (`cargo tree`);
     - 12:27 (no `Keyword` in parser non-test code);
     - M21-03:31 (`grep default_schema`);
     - M22-02:28 (`cargo tree`).
   - Generated tests appear where hand cases would miss things:
     - 05:33 (every mapped span lands on char boundaries);
     - 13:32 (every significant token is inside a lowered or a not-checked part);
     - 15:19 (long chains per operator level per dialect).

3. **Delete as you go (R14) is a done-when item, not an aspiration.**
   - 03:35 deletes the interpreter, `spec::seq` and `ParserExtension`.
   - 10:24 and 10:36 delete `chronicle-dialect`, `HookEngine` and `ErrorId`.
   - M21-03:19 deletes `SessionDefault` and friends.
   - 13:19 deletes the dead milestone strings.
   - 01:25 allows no alias for `standard`.
   - 08:27 deletes `snowflake_poc.jsonl`.

4. **Behaviour-neutral refactors are guarded by ratchets.**
   - 08's accepted-lists come before 12 (12:5). 10, 11 and 12 each require harness and corpus results "unchanged".
   - 03 allows only named exceptions (gated forms), "each with a test showing it rejected in `ansi` and accepted in its dialect" (03:33).

5. **Honesty is first-class.**
   - "Claims match the code" (conventions.md:14) is enforced by tickets: 13 (count), 14 (README numbers with dates), and 16:40 (design claims only what tests show).
   - The review panel's findings were converted the same day into tickets. They have line citations I re-verified, an explicit ordering ("13 and 14 first because they make the claims true", spec:29), and no inflation of scope.

6. **Flexibility mechanisms (low lock-in).**
   - **Minimal extension points that grow on evidence:**
     - `BindingOptions` "starts with what this milestone needs … each option is added with a test that shows the difference" (M22 spec:43; 10:29);
     - the declaration vocabulary "grows by real cases" (design.md:210).
   - **No default base dialect.** `.extends(ansi::dialect())` is explicit (10:13, 10:39). ANSI is not privileged, so a second dialect does not inherit ANSI by accident.
   - **No stability promises before release:**
     - kind numbers "need not be stable" (02:24);
     - `chronicle.toml` has "no compatibility promise before the first release" (M21:28);
     - `#[non_exhaustive]` is revisited at the first release (R13).
   - **Closed by default, opened deliberately.** Unknown TOML keys are errors until a milestone adds them (M21-01:52).
   - **Every assumption has an escape route:** research tickets, plus "proposed change put to the user before decisions.md changes" (M22-01:30).
   - **Out of scope in every ticket.** Each defers by name to the owning ticket, so scope creep is visible. For example, the `IF EXISTS` guards were explicitly sent to M26 (03:26).

7. **Architectural practice.**
   - **Dependency direction is explicit and testable:**
     - the binder takes only `&NameRules` and `&BindingOptions` (10:21; D21);
     - the binder no longer depends on the catalog (M22-02);
     - side crates use only public API (conventions.md "No back doors").
   - **"A row in the crate map before a crate"** (D27) recurs in M21-01:38, M22-02:19, M22-12:17 and M30:22. Ownership is decided before code is written.

8. **DRY where it should be.**
   - One registration per construct holds parsing and lowering (`P: SyntaxHook + LowerHook`, 07:18).
   - One `DialectError` flattens each layer's errors (10:19).
   - One shape contract per core node kind, checked over every dialect (11:20).
   - One depth rule for every layer (15:18).
   - One source-set interface for disk, memory, editor buffers and embedded strings (05:16; M30:16; M31:16).
   - One checks mechanism for every rule family (M22-12; M26:15).

9. **Pragmatism in sequencing.**
   - 16 waits for 10 to avoid double edits (16:30).
   - 03's Answer must list the remaining `DialectSyntax` constructs "so 07 knows what to lower" (03:25). 07's "first output" is the exact Postgres list (07:22).
   - 04, 05, 06 and 08 run in parallel with the hook chain (spec:29). As the prior review corrected, only 07 waits on the re-layering.

---

## The 10 best-designed tickets, ranked

1. **M20-13 Honest not-checked count.**
   - The defect is cited correctly (lower.rs:408-433 [V-code]).
   - It reuses an existing pattern (lower.rs:283-331).
   - It adds a generated invariant against future drops (13:32).
   - It is explicitly interim, deferring the real fix to 06 (13:24).
   - It is small, unblocked, and fixes a false user-facing claim.
2. **M20-16 Harden hooks.**
   - Four real, verified bugs (hook.rs:130-134, 226-228; parser.rs:214-218).
   - The slice is the exact failing pattern.
   - It prefers designs that make misuse impossible (16:24).
   - The docs are tied to the tests (16:40).
   - It is sequenced to avoid rework (16:30).
3. **M20-10 Dialect layer split.**
   - It fixes a proven inversion.
   - Six mechanical done-when items (10:36-41).
   - Incremental steps, each green (10:28).
   - No speculative `BindingOptions` (10:29).
   - The D90 contradiction is now resolved (design.md:124).
4. **M22-01 dbt research.**
   - Falsifiable claims (01:14-16).
   - It protects decisions.md (01:30).
   - It produces the milestone's acceptance fixture, with the licence checked (01:31).
5. **M20-02 SyntaxHook tracer (resolved).**
   - One construct end to end.
   - 17 guarantee tests exist [V-code].
   - The Answer records behaviour changes and its superseded placement.
   - It surfaced the design flaw early.
6. **M21-01 `chronicle.toml` tracer.**
   - Thinnest path.
   - Typo and secret-key errors.
   - Order independence.
   - Closed format until used (01:52).
   - Crate-map row first (01:38).
7. **M22-02 Binding reads semantic models.**
   - The dependency direction is reversed under unchanged tests (02:27).
   - `cargo tree` check (02:28).
   - Unresolved names are never dropped (02:18).
8. **M20-15 No stack overflow.**
   - One depth rule for every layer, recorded in design (15:18).
   - Concrete 200k-term, every-mode, default-stack done-when (15:25).
   - A correct diagnosis of why `MAX_DEPTH` misses left-assoc chains (15:9; parser.rs:42).
9. **M21-03 Layered context, no default schemas.**
   - Precise deletions with a grep done-when (03:19, 03:31).
   - Each layer tested by removal (03:27).
   - Explain data is captured for M30 (03:21).
10. **M22-12 Checks mechanism.**
    - One mechanism for every consumer.
    - Exact `--allow`/`--deny` ordering tests (12:31-32).
    - Suppression keeps facts in the model (12:28).
    - Fix blocking is tested (12:33).
    - Crate-map row first (12:17).

Honourable mentions:

- **M20-12** (no `Keyword` in the parser, guarded by 08's lists);
- **M20-08** (two-way accepted-list ratchet);
- **M22-03** (paired order and duplicate tests);
- **M22-09** (certainty that callers cannot ignore).

---

## Concessions, for credibility

- **Stale references** [V-doc]:
  - M21-01:51 "upstream projects (05)" (moved to M22-13);
  - M26 spec:23 "`standard`".
- **No parse-rate floor for M20's exit** (14:29 defers it). The Postgres corpus that 07 must satisfy is grown by 08 itself (08:20).
- **Size.** M20-06 and M20-10 are each multi-week tickets [Inf]. M20 has 16 tickets, most of which change no behaviour before 07.
- **Ordering wrinkles:**
  - the M22 order note omits 12's M21-01 blocker;
  - 05 tests a state that 09 introduces.
- **M20-13's "Blocked by:" is an empty line** rather than omitted. This is cosmetic.
