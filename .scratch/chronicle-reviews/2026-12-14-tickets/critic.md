# Critic: Chronicle tickets (M20 to M31, later)

Read-only review. Paths are relative to `/Users/abuadan/Github/monorepo/` unless absolute. "Verified" means I read the cited text or code. "Inferred" means it is reasoned from the cited text but not executed.

**Snapshot warning.** The tickets changed while I was reviewing. `.scratch/chronicle-m20-base/spec.md`, `07-…` and `08-…` were rewritten at 18:45 on 14 Dec, adding a 95% parse-rate floor and a frozen corpus. I re-read them, and everything below cites the 18:47 state. The floor closes the previous panel's "no parse-rate floor" finding (#17/M2). It also opens new problems, listed under M20-07 and M20-08.

---

## M20 Base foundations

### M20-06 Owned AST shape: oversized, and its printing design is undecided and contradicts D90 (High)

- **Oversized (verified).** 06:16-22 asks one ticket for:
  - every core construct: select list, `WHERE`, joins, `GROUP BY`, `HAVING`, set operations, windows and frames, `ORDER BY`, `LIMIT`, `DISTINCT ON`, `INSERT`, `UPDATE`, `DELETE`, `MERGE`, `CREATE`, `ALTER`, `DROP`, constraints, `GRANT`, `REVOKE`, `COMMENT`;
  - `Wildcard`;
  - `QUALIFY`, `PIVOT`, `UNPIVOT`, `LATERAL`, array-to-rows and path access;
  - the `Extension` node;
  - statement effects;
  - operator identity;
  - written equality and hashing that ignore parentheses;
  - `Visit`, `VisitMut` and `Display`.

  For scale, today's `chronicle-ast` is 1,613 lines (`lib.rs` 286, `lower.rs` 1,327). The ticket asks for roughly the whole of sqlparser-rs's `ast` module plus visitors and a printer, in one "done when".
- **Printing contradicts D90 (verified text; the consequence is inferred).** 06:22 says "`Display` for a target dialect".
  - `Display::fmt` takes no parameters, so it cannot be "for a target dialect".
  - D90 (decisions.md:50, :57) says no crate below authoring names a dialect, and the AST layer is below authoring.
  - D73 (decisions.md:48) makes precedence relative per dialect. Printing without the parentheses that equality ignores (D24) therefore needs the dialect's operator levels to know where to put them back.
  - D90's parts list (decisions.md:53; design.md:176-180) has no printing part.

  06:35's "`Display` prints SQL that re-parses to an equal AST" does not say which dialect re-parses it. There is no design for printing `Extension` nodes, or a dialect spelling lowered into a core block, back to its dialect.
- **Fix: split.**
  - 06a: query shape (select list, `WHERE`, `GROUP BY`, `HAVING`, `ORDER BY`, `LIMIT`, `Wildcard`). This is what M22-05, 06 and 08 need.
  - 06b: DML and DDL shapes.
  - 06c: dialect building blocks (`QUALIFY`, `PIVOT` and the rest), done with 07, which is their only consumer.
  - 06d: visitors and printing, after a decision on who prints (a "Printing" dialect part, or print only canonical ANSI).

  Defer `Display` until a consumer exists. No milestone up to M29 needs it; the formatter is not on the roadmap.

### M20-07 Lowering hooks: the new floor turns it into an unsized "all of Postgres DDL" ticket (High)

- **The floor and "no `DialectSyntax`" together (verified).** 07:29-30 now require:
  - 95% of a frozen corpus of 500 or more statements to parse;
  - every parsed statement to lower with no `DialectSyntax`.

  08:20 sources that corpus from `target/run/`, `pg_dump --schema-only` and migration folders.
- **What that means in practice (inferred).** `pg_dump --schema-only` output is dominated by:
  - `SET …` and `SELECT pg_catalog.set_config(…)`;
  - `CREATE EXTENSION`, `CREATE FUNCTION … $$…$$`, `CREATE TRIGGER`;
  - `CREATE SEQUENCE` and `ALTER SEQUENCE … OWNED BY`;
  - `ALTER TABLE ONLY … ADD CONSTRAINT` and `ALTER … OWNER TO`;
  - `CREATE INDEX … USING btree`;
  - `COMMENT ON` and `GRANT`.

  Each one needs a syntax hook and a lowering, or a declared `Extension` with statement effects. The ticket's example list (07:22: `::`, `DISTINCT ON`, `ILIKE`, `RETURNING`, `ON CONFLICT`, subscripts) is a small fraction of that. Then "the exact list is this ticket's first output", so the ticket cannot be sized until it has started.
- **It also bundles Snowflake (verified).** 07:13 and :34 add Snowflake `QUALIFY` and `@stage`, and 07:32 adds a test dialect.
- **The previous panel's fix is not taken (verified).** 07 is still blocked by 03 and 10 (07:5). 03 is blocked by 11 and 12 (03:5). So every Postgres hook waits behind four tickets that 10:9, 11:30, 12:26 and 03:33 each say change no behaviour. The final review's action 4 ("let 07 start… or split M20a/M20b") was not adopted.
- **Fix.**
  - Split 07 by family: expressions (`::`, `ILIKE`, subscripts), query clauses (`DISTINCT ON`, `RETURNING`), DML (`ON CONFLICT`), DDL and session statements (`SET`, `CREATE INDEX`, sequences, `OWNER TO`, `COMMENT`), and Snowflake.
  - Allow DDL-and-session statements to lower as `Extension` statement declarations whose only effect is `session change` or `none`.
  - Move the M20 exit to M20b, so M20a (the layer split) can close.

### M20-08 Frozen corpus contradicts D86 and its own title; it duplicates M22-01's dbt build (Medium)

- **Contradiction (verified).** 08:20 says "Later additions go in a separate file that does not count toward M20's floor". That makes two Postgres corpus files. The ticket's title and goal (08:1, :9) are "one file per dialect", and it merges Snowflake's two files for exactly that reason. D86 (decisions.md:153) says "one file per dialect".
- **Duplicate work (verified text).** 08:20 needs compiled dbt `target/run/` output from public projects. M22-01:29 needs "builds of at least one real open-source dbt project on Postgres". That is two separate dbt-plus-Postgres builds, months apart. Running dbt also needs a Python dbt install, which the user's tooling rule (Bazel-pinned tools only) does not cover (inferred).
- **Mixed units (verified).** The floor counts statements (spec.md:20, "statements"), but corpus entries are `{id, sql}` cases (D86). A `pg_dump` file is one case holding hundreds of statements. The ticket does not say whether `corpus_report` splits cases.
- **Redundant clause (verified).** spec.md:20, "never falls below its value when M20 started". The upstream ratchet already fails on any change in either direction (D86; 08:18).
- **Fix.**
  - Make the frozen file the one Postgres file, and append later cases to it with a `frozen: false` marker, or keep a list of frozen IDs.
  - Do M22-01's dbt build once, early, and feed both tickets from it.
  - Define the unit (split cases into statements).

### M20-10 Split the dialect layer (Medium)

- **A done-when that is already true (verified).** 10:37 says "`cargo tree -e normal -p chronicle-views` lists no `chronicle-parser`". Today `chronicle-views/Cargo.toml` has parser only under `[dev-dependencies]`, and its normal dependency `chronicle-dialect` depends only on types, lexer and syntax. The check passes before any work. Replace it with a check that has teeth: "no crate below authoring has `chronicle-authoring` or `chronicle-dialects` in its normal tree".
- **The binder's inputs disagree in three places (verified).**
  - 10:21 gives the binder and catalog `&NameRules` and `&Words`, plus "the dialect's name as a label".
  - D90 (decisions.md:53) gives the binder `&NameRules` and `&BindingOptions`.
  - The M22 spec (:43) also adds "the dialect's name as a label".
- **The label defeats D21 (verified text).** D21 (decisions.md:32) says the binder takes "never the dialect, so it cannot branch on which dialect it has". A name string lets it `if name == "postgres"`. Pass an opaque label type with no `Eq` against literals, or none at all (findings get the dialect name from the front end).
- **A premature dependency (verified).** 10:22 and design.md:124 put the binder and catalog above authoring now. That gives them normal dependencies on the parser, views and AST through authoring, for declarations that do not exist until 07, M23 and M24. Move the dependency edge when the first declaration lands.
- **Incomplete parse signature (inferred).** `parse(source, &syntax)` (10:13, :18) cannot lex or check reserved words without `LexicalConfig` and `Words`. design.md:176-177 puts those in `LanguageData`, not `Syntax`. Either `Syntax` embeds language data, which duplicates it, or the signature is incomplete. Settle it in the ticket.

### M20-11 Engine places: horizontal slicing, speculative T-SQL, and ordered before the fix to the guarantees it copies (Medium)

- **Speculative generality (verified).** 11:28 requires "a test dialect enables `GO` as a batch separator". T-SQL appears nowhere in the roadmap, M31 or `chronicle-later/spec.md`; the later dialects are BigQuery, DuckDB and Snowflake.
- **Horizontal slicing (verified text; the cost is inferred).** All eight places get guarantee tests against a test dialect (11:13, :27) before 12 shows which ones ANSI needs. The project's own method elsewhere is vertical tracers (M20-02, M21-01).
- **Order against 16 (verified).** 16:11 says the progress guarantee is broken: `bump` does nothing at end of input, and there is no `at_end`. 11:27 tests "progress" at seven new places. Both tickets are blocked only by 10, with no order between them (spec.md:30, "16 follows 10"). If 11 goes first, it multiplies a broken guarantee across seven places, and 16 then reworks each one.
- **Fix.**
  - Make 11 blocked by 16, or merge 16 into 11.
  - Add each place in 12 when ANSI's port first needs it.
  - Drop `GO` until a dialect with batch separators is scheduled.

### M20-15 No stack overflow: the key decision is left open, it can regress real SQL, and it is unordered against the layers it must cover (Medium-high)

- **The decision is left open (verified).** 15:18 says "each becomes iterative, or the depth is bounded…; choose one rule". That choice is the ticket.
  - **"Iterative" (inferred):** every future walker must be iterative forever: 06's visitors, `Display` and equality, M22's binder, M22-11's operator tree and M23's type checker.
  - **"Bounded" with `MAX_DEPTH = 256` (`chronicle-parser/src/parser.rs:42`), applied to left-associative chains (inferred):** a generated `WHERE id = 1 OR id = 2 OR …` with 300 terms becomes a syntax error. That is a regression on real tool-generated SQL.
  - Neither option is guarded: no done-when says "a 10,000-term `OR` chain still parses".
- **The obvious third option is missing.** Flat n-ary nodes for associative operators. That one changes the CST and AST shapes, so it must be decided before 06 fixes `BinaryOp` and D24 equality.
- **Ordering (verified).** 15 has an empty `Blocked by` (15:5), and spec.md:30 says to start it at once. Its done-when (15:25) covers "every library layer", including "visitors" and the AST's "equality, hashing" (15:17), which 06 has not built yet. Whatever 15 proves is re-broken or must be re-proved by 06 and M22.
- **Fix.**
  - Decide now: flat n-ary chains plus the existing depth bound for real nesting. Record it in design.md.
  - Make 06 blocked by that decision.
  - Add a done-when that a 10k-term `OR` chain parses and lowers.
  - Add a long-chain invariant test to every later walker ticket.

### M20-16 Harden hooks (Low-medium)

- **Line numbers go stale quickly (verified).** 16:11-12 cite `chronicle-dialect/src/hook.rs:130-134` and `:226-228`. They are correct today, but 10 deletes that file before 16 can start (16:5). Cite symbols, not lines.
- **A heuristic where a guarantee is possible (verified).** 16:23 adds a "no-progress budget", while 16:24 already prefers making errors impossible by construction. Once `bump` at end of input is an error (16:22) and `at_end` exists, a loop that only calls `at` is the remaining case. A budget is a heuristic with a magic number. Prefer the structural fix and keep the budget only as a debug assertion.

### M20-13 Honest not-checked count (Low)

- **Temporary code without the scaffold marker (verified).** 13:18 adds a `NotCheckedReason` clause variant "until 06", but does not require the `// SCAFFOLD(M20-06)` marker that R14 (conventions.md:65) mandates for temporary code.
- **Double counting (inferred).** `unconsumed_subqueries` (`chronicle-ast/src/lower.rs:427`) already counts a subquery in the select list as `SubqueryInExpression`. Counting the whole select list as one not-checked part either double-counts it or must suppress the inner one. The ticket does not say which.
- **A done-when that cannot be met as written (verified text).** 13:32: "every significant token of every `SELECT` lies inside a lowered part or a not-checked part". The `SELECT`, `FROM` and `WHERE` keywords themselves are in no part. Define "part" or exclude clause keywords.
- **Fix.** Add the SCAFFOLD marker, state the outermost-wins rule, and tighten the invariant.

### M20-14 Measured coverage (Low)

- **Counts in three places (verified).** 14:13 and :19 put dated counts in README, roadmap and conventions.md. roadmap.md:14 says "Current counts are kept in one place, conventions.md". That is DRY in the wrong direction, and three copies will drift. Put the numbers in conventions.md and link to them from the other two.
- **Overlap with 08 (verified).** 14:17 and 08:19 both switch `upstream_dialect` to Postgres. The previous panel showed the number does not move (20/207 either way). Give the line to one ticket.

### M20-05 Source set and mapped spans (Medium, premature)

- **No consumer in M20 (verified text).** Mapped spans are a done-when of M20 (spec.md:26), but nothing produces joined text until M27 (placeholders and logical sources) or M31 (SQL inside strings). The roadmap's justification (roadmap.md:52, "binding (M22)… build on them") does not hold: M22's tickets never use mapped spans.
- **Fix.** Keep the `SourceSet` trait and disk implementation, which M21-01 needs (M21-01:5). Defer mapped spans to M27-03, where placeholders give them a real test.

### M20-03 Port rules (Low-medium)

- **Inconsistent rule for leaks (verified).** 03:18 gates the `::` and `$` leaks out of ANSI in M20. 03:26 leaves `IF [NOT] EXISTS`, the same kind of leak, to M26. The M26 spec then turns `DROP TABLE IF EXISTS` into a syntax error under `ansi` in a lint milestone. A parse-behaviour change does not belong in `chronicle-lint`.
- **Fix.** Gate the guards in 03 with the other leaks. M26 keeps only the rerun-safety rule.

### M20-04 `run(registry)` (Low)

- **Rework after 10 (inferred).** 04 is blocked only by 01, but 10 moves `Dialect` and the registry's element type into authoring. Doing 04 first means reworking it. Block it on 10, or accept the churn explicitly.

---

## M21 Project description

### Broken or missing dependencies and stale references (Medium, verified)

- **M21-04 needs M21-03.** M21-04:25 requires "`dev` and `prod` with different `database` values give different fully qualified keys". Full qualification of keys is M21-03:18. M21-04 is blocked only by 01 (M21-04:5).
- **Stale ticket number.** M21-01:51 lists "upstream projects (05)" as out of scope. There is no M21-05: it moved to M22-13 (M21 spec:26).
- **Wrong milestones for `[rules]`.** M21-01:52 says `[rules]` keys are "read as errors until … (M24, M27, M28)". `[rules]` arrives in M22-12 (M22-12:19, :32).
- **A file deleted in M20.** M21-03:39 updates the "`chronicle-dialect` `//!` docs". That crate is deleted by M20-10 (10:24), and M21 runs after M20.

### `BindingOptions` and searched schemas contradict each other (Medium, verified)

- M21-03:20 makes dialects declare "the schemas an engine always searches" in M21.
- M20-10:29 says "`BindingOptions` is not created here: it arrives with its first option in M22".
- The M22 spec (:43) lists "searched schemas (D50)" among M22's first options.
- D21 (decisions.md:32) names "searched schemas (D50)" as a binding option.

So the first binding option is built in M21, by a ticket that does not mention `BindingOptions`. Fix: M21-03 creates `BindingOptions` with that one option, and M22's spec and 10:29 are corrected.

### Done-when items that are met trivially or are speculative (Low-medium, verified)

- **Trivially met.** M21-01:44, "the same findings for any file order". Each file is checked alone in M21 (spec:26), so order cannot matter.
- **Building for a case that cannot happen.** M21-04:19 names the environment in each finding's header "when it differs from the run's (it never does in one run, but the field is there for M25's formats and M29's comparisons)".
- **Unproven parallelism in the tracer.** M21-01:37 adds `rayon` to the thinnest tracer slice. Defer it until a run is measured slow.
- **A test that cannot run yet.** M21-03:30, "a built-in function in `pg_catalog` would resolve". Function resolution does not exist until M23. The parenthetical admits it is tested with something else, so say "a relation in an always-searched schema".
- **A vague milestone exit.** The M21 spec (:19), "findings differ where the contexts differ", does not say which findings or how they differ.

### Comment directives grow with no owner (Medium, verified by grep)

The documents specify at least six in-file directive forms, each designed in a different milestone:

| Directive | Introduced in |
|---|---|
| `-- chronicle: engine=` | M21-02:19 |
| header `search_path=` | M21-03:13 |
| `-- chronicle: expect(…)` | D53; M24-8 |
| `-- chronicle: deprecated` | design.md:545; M26-10 |
| `-- chronicle: materialized` | design.md:576 |
| assertion-file headers | D53 |
| generated-declaration headers | D32; M28-3 |

Only M21-02 fixes a syntax ("every dialect lexes the same way"). Fix: M21-02 defines one directive grammar (key, `=value` or `(args)`, leading comments only, dialect-independent), and every later ticket extends it.

---

## M22 Binding a project

### The dependency graph is wrong in four places (High, verified)

1. **07 and 08 are circular.** M22-07:26: "view columns derived, including … `*` (with 08)". M22-08:20: "inside a view, expansion timing follows the dialect's re-resolution policy (D13, 07)". Neither is blocked by the other (07:5, 08:5).
2. **03 uses 09's states without being blocked by it.** M22-03:21 needs `Conflicting` and `Unknown(DependsOn)` ("09 supplies the states"), but 03 is blocked only by 02.
3. **05 has the same problem.** M22-05:31, "a column of a relation whose columns are not all known is not an error (09 gives the state)", but 05 is blocked only by 02.
4. **The certainty core comes after its users.** 09 is the type every other ticket emits, yet the spec (:40) puts it alongside 03 and 05. 03 and 05 will invent interim states that 09 then refactors.

Fix:

- Order the chain 02 → 09 → (03, 05).
- Make 08 core expansion (no views) and 07 blocked by 08, with view timing in 07.

### M22-11 operator tree: planner plumbing in the binding milestone, duplicated in M24, with a premature lock-in (Medium-high, verified)

- **Wrong milestone.** The M22 done-when (spec:35) requires "every query has an operator tree". The milestone's user-facing aim is "every unknown name with a fix" (roadmap.md:39). The tree's consumers are M24 (lineage and derived properties) and third-party planners, and planners are a non-goal (README "Not goals"; D14).
- **Duplicated in M24.** M22-11:20 derives "nullability (through outer joins), unique keys, row behaviour, and write feeds". M24 ticket 3 is "Derived properties from the operator tree: nullability, keys, row behaviour (D28)".
- **Locks in CTE inlining.** M22-11:19 and :29 require that "a CTE used once and the same text as a subquery give equal trees". That commits to inlining CTEs into the tree, a structural choice. Multi-use and recursive CTEs need a DAG or shared node, and D28 says "no rewriting".
- **A check for a non-goal.** M22-11:30 adds a "well-formedness check on a tree handed back (D14)". It serves only optimisers, a non-goal, and has no user.
- **Fix.**
  - Move 11 to M24 as its first ticket and merge in M24-3.
  - Drop the CTE-equals-subquery requirement until a consumer needs it.
  - Defer the well-formedness check to whoever builds on it.
  - Remove the "operator tree" line from M22's done-when.

### The M22 exit depends on a research ticket whose likely answer breaks D58 (Medium-high)

- **The dependency (verified).** The M22 done-when (spec:32) uses a dbt `target/run/` project. D58 (decisions.md:143) asserts that models arrive there as definitions (`create view ... as`).
- **The likely answer (inferred from dbt-postgres's table and view materialisations).** The `main` statement written to `target/run/` creates `"<model>__dbt_tmp"` and renames it outside that file. If so, every downstream model's reference to `<model>` has no defining file, and M22's exit reports a false unknown for every ref.
- **Decision before evidence (verified).** M22-01:24 lists `__dbt_tmp` only as a source of "false findings", not as a threat to D58's first claim. D58 was decided before its research.
- **Fix.** Run M22-01 now, before M20-08 freezes its corpus, and make D58 provisional until it answers.

### M22-12 checks mechanism: fix blocking is premature (Medium, verified)

- M22-12:20 and :33 implement D63 fix blocking, tested with "a test rule that blocks `add-if-exists` fixes".
- The only producers of such fixes are rerun-safety and data-safety rules in M26 (D63 is about `IF EXISTS` against data loss).
- Nothing in M22 applies fixes.

Defer the fix-blocking half to M26.

### M22-09 certainty core: built for sources that do not exist yet (Low-medium, verified)

- M22-09:19 requires "provenance on every fact: observed (source, time), inferred, asserted, built in".
- Observed sources arrive in M28, assertions in M24, built-ins in M23.
- Building the four-way provenance enum now, with three variants unconstructible, is speculative.

Add the variants with their milestones.

### M22-07 view policies duplicated in M24 (Medium, verified)

- M22-07:19 implements Postgres's view re-resolution and drop policies.
- The M24 spec's done-when (:14) and ticket 5 implement "views … with their policies (D13)" again.

Say which owns what, or drop the M24 line.

### `ObjectKey` is reshaped by six tickets in a row (Medium)

| Ticket | Change |
|---|---|
| M20-10 (:21) | catalog takes `&NameRules` |
| M21-03 (:18-19) | fully qualified; `default_schema` removed in `key.rs` |
| M22-02 (:19) | moves "to where both crates can use them", crate undecided |
| M22-05 (:20) | `ObjectKey::Column` |
| M22-06 (:20) | `ObjectKey::Local` |
| M24-2 | the open form for dialect kinds |

The citations are verified; the churn cost is inferred. Fix: decide the home and the open form once, in M22-02 or before it, and let the later tickets add variants.

---

## M23 to M31 and later (title-only specs)

- **M23: built-ins in the catalog contradict D29 (High, verified).** The done-when (M23 spec:14) says "Postgres built-in functions … are catalog entries with *built in* provenance, and type-check". D11 (decisions.md:84) says built-ins are "looked up like user objects", and D23 (decisions.md:44) says new syntax lowers to calls "resolved against the catalog". M20-07:20 repeats it. But D29 (decisions.md:94) says "Binding reads only semantic models; there is no catalog lookup interface under binding", and D30 puts the catalog above semantic models. D90 hedges with "a signature type shared by a built-in declaration and a catalog entry", which means two representations of every built-in.
  - Fix: one sentence in D11, D23 and the M23 spec. Built-ins are resolved from dialect declarations by the binder and type checker; the catalog *mirrors* them as facts for queries. Drop "resolved against the catalog" from D23 and M20-07.
- **M24: a planner check and acceptances in the wrong place (Medium, verified).**
  - The done-when (:17) builds a "test crate outside Chronicle [that] plans `SELECT a + b …`" from public API. That is a planner check for a stated non-goal (README "Not goals").
  - Acceptances, the baseline and the ratchet (tickets 8-10) depend only on the checks mechanism (M22-12) and stored formats. Putting them after types and the catalog delays the main adoption tool for existing projects ("adopt with a baseline").
  - Fix: drop ticket 11, and move tickets 8 and 10 to right after M22-12.
- **M26 (Low, verified).**
  - The spec (:23) still says "checked 14 December 2026, `standard` and `postgres` alike". `standard` was renamed by M20-01.
  - Statistics rules (ticket 9) ship before M28 can fetch any statistics, so until then they can only say "size unknown".
- **M27 (Low, verified).** Done-when (:22) says "Q1 … is decided before this milestone starts", but ticket 6 (:37), *inside* M27, is the Q1 research. Move it to the end of M24, or drop the done-when line.
- **M29 (Low, verified).** The notes (:27) say comparison "matches by key, then by fingerprint", but fingerprints are ticket 8, the last one, after renames (4) which need them as evidence. Reorder.
- **M31 (High, a strategic carry-over the tickets do not address).** It bundles federated catalogs, SQL inside strings, shared metastores and "a second full dialect [that] passes its corpus as Postgres did in M20" (M31 spec:15). On its own, the last item is an M20-sized job: M20 has 16 tickets. Until then, the D90 dialect abstraction is validated by one real dialect for ten milestones. The previous panel flagged "no second dialect until M31", and none of today's edits change it. Fix: pick Q4 now, and put a thin second dialect (lexing, ten hooks, its corpus) beside M20b's Postgres work. Keep federation in M31.

---

## Cross-ticket flaws

1. **Behaviour-neutral chain still blocks the only user-visible M20 work (verified).** 10:9 ("Behaviour does not change"), 11:30, 12:26 and 03:33 each require unchanged results, and 07 waits on all of them. The previous panel's top re-plan action was not applied.
2. **Previous-panel findings with no ticket (verified by grep over `.scratch/chronicle-m2*`, `m3*` and `later`):**
   - `#[non_exhaustive]` on 3 enums against R13 (`error.rs:86`, `:115`; `expectation.rs:12`);
   - `Expectation::Named` against design.md:222's "no prose fallback" (`chronicle-dialect/src/expectation.rs:37`);
   - the hard-coded `InMemoryCatalog::new(Completeness::Complete)` against D10(32) "unknown is not wrong" (`chronicle-cli/src/lib.rs:175`). M22-09 changes the semantics but never names this site;
   - positioning against sqlglot, SQLFluff and Squawk;
   - fuzzing (explicitly "later", 15:30, although 15 is the natural home for a grammar fuzzer).
3. **Grooming process overhead (verified).**
   - 09 is a 451-line "grilling" ticket whose agreed ticket split (09:410-417, tickets 10-13) was changed again "when the docs were written" (09:442).
   - The specs were rewritten again during this review.
   - Five of the last six commits are documentation or grooming (`git log` since 1 Dec: c57cf88, c0f6855, 3de208a, 2fc4995, c116a75).

   Tickets are being re-planned faster than code lands (inferred). Fix: freeze M20's tickets after this panel, and add "re-groom only on a failed done-when" to D69.
4. **Done-when items a grep can satisfy (verified).** M20-01:26 and M21-03:31 (`grep … finds nothing`), and 12:27 ("no `Keyword` variant is named in `chronicle-parser`'s non-test code"). Today there are 16 `Keyword::` uses across six grammar files. These checks are trivially gameable by renaming (for example through a re-export or `kw!`) and say nothing about behaviour. Pair each with a behavioural test.

---

## The 10 most damaging problems, ranked

| # | Problem | Severity | Evidence | Fix |
|---|---|---|---|---|
| 1 | **M20-07 is an unsized "all Postgres DDL" ticket.** The 95% floor on a corpus that includes `pg_dump`, plus "no `DialectSyntax`", plus Snowflake, behind the four-ticket neutral chain (03 → 12 → 11 → 10) | High | 07:5, :13, :22, :29-30; 08:20; 03:5 | Split 07 by family. Allow session and DDL statements as declared `Extension`s. Split M20a (layer) from M20b (Postgres) |
| 2 | **M20-06 is a whole AST, visitors and printer in one ticket.** "`Display` for a target dialect" contradicts D90's "no dialect below authoring" and D73's per-dialect precedence | High | 06:16-22, :35; decisions.md:48, :57 | Split into 06a to 06d. Decide who prints before 06d |
| 3 | **Built-ins "in the catalog" against D29's "no catalog lookup under binding".** It flows into M20-07 and M23 | High | decisions.md:44, :84, :94; M23 spec:14; 07:20 | Built-ins resolve from declarations; the catalog only mirrors them |
| 4 | **The M22 dependency graph is broken.** 07↔08 cycle; 03 and 05 depend on 09's states without blocking; certainty comes after its users | High | M22-07:26; 08:20; 03:5, :21; 05:5, :31 | Order 02 → 09 → 03/05 → 06 → 08 → 07 |
| 5 | **M20-15 leaves the depth rule undecided, unordered against 06, with no guard for long `OR` chains.** `MAX_DEPTH = 256` would reject real generated SQL; flat n-ary chains are not considered | Medium-high | 15:5, :17-18, :25; parser.rs:42 | Decide flat n-ary chains now; make 06 depend on that; add a 10k-term `OR` test |
| 6 | **M22-11 puts optimiser plumbing in the binding milestone.** Duplicated by M24-3; CTE-inlining lock-in; a "handed back" check for a non-goal | Medium-high | M22 spec:35; 11:19-20, :29-30; M24 spec ticket 3, :17 | Move to M24; drop the CTE equality and the well-formedness check |
| 7 | **The M22 exit and D58 rest on unrun dbt research.** `__dbt_tmp` naming probably breaks "models arrive as definitions"; two separate dbt builds (M20-08, M22-01) | Medium-high | decisions.md:143; M22-01:24, :29; 08:20; dbt behaviour inferred | Run M22-01 first. D58 provisional. One dbt fixture shared |
| 8 | **11 and 16 ordering and over-engineering.** 11 copies the broken progress guarantee to seven places before 16 fixes it; T-SQL `GO` with no T-SQL planned; 10's `cargo tree` done-when is already true | Medium | 11:27-28; 16:11; spec.md:30; `chronicle-views/Cargo.toml` | Make 11 blocked by 16; drop `GO`; give 10 a real dependency check |
| 9 | **`BindingOptions` and dialect identity contradict each other.** Searched schemas built in M21-03 while 10 and the M22 spec say `BindingOptions` starts in M22; the binder's inputs disagree (`&Words` against `&BindingOptions`); "dialect's name as a label" defeats D21 | Medium | M21-03:20; 10:21, :29; M22 spec:43; decisions.md:32, :53 | M21-03 creates `BindingOptions`; one input list; no name string in the binder |
| 10 | **Unowned cross-cutting designs.** Six-plus `-- chronicle:` directive forms across M21 to M28 with no single grammar; `ObjectKey` reshaped by six tickets; view policies in both M22-07 and M24; dated counts in three documents | Medium | M21-02:19; M21-03:13; D53; design.md:545, :576; M22-02:19; M22-07:19; M24 spec:14; roadmap.md:14 against 14:13, :19 | One directive grammar in M21-02; decide `ObjectKey`'s home in M22-02; one owner per concept |

Smaller items, all verified:

- D86 "one file per dialect" against 08's second Postgres file;
- M21-04's missing block on M21-03;
- stale references (M21-01 "(05)", M21-03 `chronicle-dialect` docs, M26 `standard`);
- M27's Q1 timing contradiction;
- M24's planner door check;
- 13's missing SCAFFOLD marker and its unmeetable token invariant;
- mapped spans (M20-05) arriving seven milestones before their first producer.
