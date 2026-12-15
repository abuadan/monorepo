# Chronicle tickets: reviewer (balanced view)

Scope: the 33 full tickets in M20, M21 and M22, the specs for M23 to M31, and `chronicle-later/spec.md`. Paths are relative to `/Users/abuadan/Github/monorepo/`. I worked read-only. The previous panel's findings (`scratchpad/panel/final-review.md`) are background; I cite them only where a ticket answers them or fails to.

Marks: **[V]** means checked against code or text (file:line given). **[I]** means inferred.

## Summary

The tickets are unusually good in form:

- every ticket has a goal, a slice, what it touches, a testable done-when and the docs it changes;
- decisions are cited by number;
- tickets 13 to 16 turn the previous panel's findings into work within a day.

The problems are in **shape and order**, not quality:

1. **A few tickets are milestones in disguise.** M20-06, M20-07, M22-03 and M22-09 are each several weeks of work for one person.
2. **Several tickets design for a consumer that is months away.** Mapped spans (M20-05), `Extension` declarations (M20-07), the operator tree (M22-11), provenance (M22-09), fix blocking (M22-12) and the `GO` separator (M20-11).
3. **The M20 order puts five behaviour-neutral tickets** (10, 16, 11, 12, 03) ahead of the work a user can feel: Postgres syntax and lowering (07). In addition, 07 hides new Postgres *parsing* inside a *lowering* ticket.
4. **Some ticket text contradicts other tickets or the code.** Examples: the done-when of 10 cannot be met before 12; M22-07 and M22-08 block each other; several M22 tickets need 09's states but are not blocked by 09.
5. **Adoption features sit far down the plan.** Machine output (`json`, `sarif`), the baseline, acceptances and the language server come late, while internal structure comes early.

None of this needs a new decision. It needs re-slicing, reordering and a few edits to ticket text.

## Ticket table

Criteria: **Aim** = helps the README aims; **Use** = value a user can feel; **Sense** = coherent goal, slice, done-when and dependencies; **Size** = within reason for one developer (5 = small); **Flex** = leaves room to change direction; **Arch** = best architectural practice; **Clean** = leads to clean code; **DRY** = DRY without bad coupling; **Prag** = pragmatic. For research and grilling tickets, Clean and DRY are scored a neutral 3.

| Ticket | Verdict | Aim | Use | Sense | Size | Flex | Arch | Clean | DRY | Prag | Reason |
|---|---|---|---|---|---|---|---|---|---|---|---|
| M20-01 rename to `ansi` | keep (done) | 3 | 2 | 5 | 5 | 4 | 4 | 5 | 5 | 4 | Resolved; a cheap naming fix with little user value |
| M20-02 `SyntaxHook` tracer | keep (done) | 4 | 3 | 5 | 4 | 4 | 3 | 4 | 4 | 4 | A good tracer; its placement was superseded a day later, but the tests carry over |
| M20-03 port rules, delete interpreter | revise | 4 | 3 | 3 | 3 | 4 | 4 | 5 | 3 | 3 | Its "test dialect adds statement, clause, infix" repeats 11's done-when; keep the porting, gating and deletion |
| M20-04 `run(registry)` | keep, after 10 | 4 | 2 | 5 | 5 | 4 | 4 | 4 | 4 | 4 | Cheap and on-aim, but `Registry` and `Dialect` move in 10, so doing it first is churn |
| M20-05 source set and mapped spans | split | 4 | 2 | 3 | 3 | 2 | 4 | 4 | 4 | 2 | The source set is needed by M21-01; mapped spans have no consumer until M27 or M31 |
| M20-06 owned AST shape | split | 5 | 4 | 4 | 1 | 3 | 4 | 4 | 4 | 2 | The right work, but it covers every construct, effects, equality, three visitors and speculative shapes in one ticket |
| M20-07 lowering hooks, Postgres | split | 5 | 4 | 2 | 1 | 2 | 4 | 4 | 4 | 2 | Hides Postgres parsing work; designs `Extension` declarations before the binder reads them; its corpus has 2 lines |
| M20-08 Postgres corpus baseline | revise, start now | 5 | 4 | 3 | 4 | 4 | 4 | 4 | 3 | 4 | Grows the corpus "where 07 needs it" (circular); no external corpus or floor; overlaps 14 |
| M20-09 groom the dialect layer | keep (done) | 4 | 2 | 4 | 2 | 3 | 5 | 3 | 3 | 3 | Sound reasoning, but it settles M23 and M24 forms (Q5, Q6) well before they are needed |
| M20-10 split the dialect layer | revise | 4 | 1 | 3 | 2 | 4 | 5 | 5 | 4 | 3 | Right direction; the "no `.extends` does not parse a query" check cannot pass before 12; the binder's parts disagree with D21 |
| M20-11 engine places | merge into 12 | 4 | 1 | 4 | 2 | 3 | 4 | 4 | 4 | 3 | Builds every place in the abstract before ANSI uses them; the `GO` separator is speculative |
| M20-12 ANSI as a dialect | revise, absorb 11 | 4 | 2 | 4 | 1 | 4 | 5 | 5 | 5 | 3 | Correct end state; slice it place by place with 11 and add a performance guard |
| M20-13 honest not-checked count | keep, do first | 5 | 5 | 5 | 5 | 4 | 4 | 4 | 4 | 5 | Small, makes a user-visible claim true; keep its coverage invariant permanently |
| M20-14 measured coverage in README | revise (docs only) | 5 | 4 | 4 | 5 | 5 | 4 | 5 | 2 | 5 | The `upstream_dialect` change repeats 08; the docs part is right |
| M20-15 no stack overflow | revise, before 06 | 5 | 4 | 4 | 3 | 3 | 4 | 4 | 4 | 3 | Leaves the rule open; should pick bounded depth by construction so 06's new types inherit it |
| M20-16 harden hooks | revise, before 11 | 4 | 3 | 5 | 4 | 4 | 4 | 5 | 4 | 4 | Good; must land before 11 adds recursive places, or be folded into 10 |
| M21-01 `chronicle.toml` tracer | revise | 5 | 5 | 4 | 3 | 4 | 4 | 4 | 4 | 3 | Good tracer; stale "upstream projects (05)"; `rayon` has no measured need yet |
| M21-02 folder rules and header | keep | 5 | 4 | 4 | 4 | 4 | 4 | 4 | 4 | 4 | Clear, with sharp done-when cases |
| M21-03 layered context, no defaults | revise | 5 | 3 | 3 | 3 | 3 | 4 | 4 | 4 | 3 | Does not say what `--project` (no `chronicle.toml`) does once nothing is assumed; tests functions before any exist |
| M21-04 one environment per run | keep | 4 | 3 | 5 | 5 | 4 | 4 | 4 | 4 | 4 | Small and coherent; could be folded into 01 |
| M22-01 research dbt `target/run/` | keep, start now | 5 | 5 | 5 | 4 | 5 | 4 | 3 | 3 | 5 | Validates the beachhead user; it should feed 08's corpus, so do it during M20 |
| M22-02 binding reads semantic models | revise | 5 | 3 | 4 | 3 | 4 | 5 | 4 | 4 | 4 | Missing blocker on M20-10 (the binder's signature changes there) |
| M22-03 project files in any order | split | 5 | 5 | 3 | 2 | 4 | 4 | 4 | 4 | 3 | Five concerns in one; uses 09's `Conflicting` and `DependsOn` but is not blocked by 09 |
| M22-04 in-file session state | keep | 4 | 4 | 4 | 4 | 4 | 4 | 4 | 4 | 4 | Clear slice |
| M22-05 columns, qualifiers, aliases | revise | 5 | 5 | 3 | 3 | 4 | 4 | 4 | 4 | 4 | Must own creating `BindingOptions`; uses 09's state without the blocker |
| M22-06 CTEs and subqueries | keep | 5 | 5 | 4 | 3 | 4 | 4 | 4 | 4 | 4 | High user value: real models are CTEs |
| M22-07 views and CTAS | revise | 5 | 5 | 2 | 3 | 3 | 4 | 4 | 3 | 3 | Blocks on 08 and 08 blocks on 07; view policies repeat M24-5 |
| M22-08 `*` expansion | revise | 5 | 5 | 3 | 4 | 4 | 4 | 4 | 4 | 4 | Break the cycle with 07 |
| M22-09 certainty core | split, move first | 5 | 4 | 4 | 1 | 3 | 4 | 4 | 5 | 2 | Foundational, so it goes first; provenance and source times have no source until M28 |
| M22-10 partial binding | keep | 4 | 4 | 4 | 3 | 4 | 4 | 4 | 4 | 4 | Real value in the CLI and the language server |
| M22-11 operator tree | defer to M24 | 4 | 2 | 4 | 2 | 2 | 4 | 4 | 4 | 2 | An IR designed before its consumer (M24's derived properties) |
| M22-12 checks mechanism | revise, after 02 | 5 | 5 | 4 | 3 | 4 | 5 | 4 | 5 | 3 | Do it right after 02 so every rule lands once; defer fix blocking (D63) to M26 |
| M22-13 upstream projects by path | defer (last in M22, or M29) | 4 | 3 | 4 | 3 | 4 | 4 | 4 | 4 | 3 | A niche case for the first user; pair it with published declarations |

### Later specs

| Spec | Verdict | Aim | Use | Sense | Size | Flex | Arch | Clean | DRY | Prag | Reason |
|---|---|---|---|---|---|---|---|---|---|---|---|
| M23 types | keep, revise ticket 5 | 5 | 5 | 4 | 2 | 4 | 4 | 4 | 4 | 3 | Strong user value; Postgres built-ins need a generation strategy, not hand entry |
| M24 catalog | split | 4 | 3 | 3 | 1 | 3 | 4 | 4 | 3 | 2 | 11 tickets mixing store, lineage, views (repeats M22-07), adoption features and a planner check |
| M25 outputs | split, pull forward | 4 | 4 | 4 | 4 | 4 | 4 | 4 | 4 | 3 | `json` and `sarif` are cheap and drive CI adoption; `parquet` and `markdown` can wait |
| M26 lint | keep | 4 | 4 | 4 | 2 | 4 | 4 | 4 | 4 | 3 | On top, as designed; moving ANSI guards breaks `DROP TABLE IF EXISTS` in the default dialect |
| M27 migrations | revise | 4 | 4 | 3 | 3 | 4 | 4 | 4 | 4 | 4 | The done-when says Q1 is decided "before the milestone starts", but the Q1 research is ticket 6 |
| M28 connect | keep | 4 | 4 | 4 | 2 | 4 | 4 | 4 | 4 | 3 | Coherent; driver dependencies still need approval |
| M29 inspect | keep, low priority | 4 | 3 | 4 | 2 | 4 | 4 | 4 | 4 | 3 | Fine for later |
| M30 language server | reorder: earlier | 5 | 5 | 4 | 2 | 4 | 4 | 4 | 4 | 3 | The most felt feature; it depends only on M22 (and M20-15, M22-10) |
| M31 across engines | split | 4 | 3 | 3 | 2 | 3 | 4 | 4 | 4 | 2 | Mixes the second dialect (it validates D90's API) with federation; choose Q4 early |
| later | revise | 4 | 3 | 4 | 5 | 5 | 4 | 4 | 4 | 4 | Fuzzing is deferred "to later" by M20-15 but is not listed |

## M20 Base foundations

### What the tickets claim, checked against the code

**M20-13**

- [V] `lower_select` keeps only `FROM` and the subqueries (`rust/crates/chronicle-ast/src/lower.rs:408-433`).
- [V] The column-expression pattern is at `lower.rs:283-331`.
- [V] The milestone strings are in `chronicle-binder/src/not_checked.rs:17-45` and `chronicle-ast/src/lib.rs:176-198`.
- [V] **Not in the ticket:** the test at `not_checked.rs:93` asserts that the message contains `"M7-04"`, so the "no milestone numbers" bullet breaks a test the ticket does not mention. Low.

**M20-14**

- [V] `upstream_dialect` maps only Snowflake (`chronicle-benchmark/src/lib.rs:64-69`).
- [V] 08 Touches already lists the same change ("the upstream Postgres corpus parsed with the Postgres dialect").
- [V] The previous panel showed the switch gives the same 20 of 207 Postgres cases. So 14's code change adds nothing to its numbers and repeats 08.

**M20-15**

- [V] `MAX_DEPTH = 256` is at `chronicle-parser/src/parser.rs:41`.
- [I] Today the owned AST holds no expressions: the select list and `WHERE` are dropped. So the AST `Drop`, equality and visitor recursion in the ticket's Touches **does not exist yet**. It arrives with 06. If 15 runs first and fixes only what exists, 06 brings the bug back.

**M20-16**

- [V] `hook.rs:131,134` ("Nothing happens at the end of input").
- [V] `parser.rs:214-218` (`if let Some(token)`).
- [V] `hook.rs:226-228` (`unwrap_or(SyntaxKind::Error)`).
- [V] `syntax.rs:510-513` (`saturating_add`).

**M20-10**

- [V] The binder calls `dialect.is_reserved_as_name`, `dialect.lexical()`, `fold`, `quoted_name`, `name_parts` and `default_schema` (a grep of `chronicle-binder`, `chronicle-catalog`, `chronicle-views` and `chronicle-ast`). The binder therefore needs `Words` and the lexer's quotes as well as `NameRules`. The ticket says `&NameRules` and `&Words`. D21 (`decisions.md:32`), D90 (`decisions.md:53`) and the M22 spec Notes say "only `&NameRules` and `&BindingOptions`". This is a textual contradiction; Low-Medium.
- [V] ANSI's skeleton keywords are hard-coded in the parser (`grammar/select.rs:26`, `grammar/query.rs:64-81`, `grammar/from.rs:21`).
- 10 keeps "ANSI's grammar ... in the parser until 12". Yet its done-when asks that "a dialect with no `.extends` ... shows a query is not parsed". With `SELECT` hard-coded in the engine, that cannot hold until 12. **Medium.** Move that bullet, and the matching phrase in the slice, to 12.

**M20-03**

- [V] `backslash_escapes: bool` and `nested_block_comments: bool` (`chronicle-lexer/src/lib.rs:360,362`).
- [V] `Escapes::of` (`lib.rs:511`).

**M20-06**

- [V] `Statement` has only `CreateTable`, `Query`, `NotChecked` and `Error` (`chronicle-ast/src/lib.rs:99-108`).
- [V] Plain column constraints are "nothing to check until M8" (`lower.rs:283-285`).

**M20-08 and M20-07**

- [V] `corpus/postgres.jsonl` has **2 lines**.
- [V] `snowflake_poc.jsonl` exists.
- [V] `pending_dialect_cases` is at `lib.rs:29`.
- The M20 done-when "the Postgres corpus lowers with no construct dropped" is therefore met by a 2-line file. The previous panel raised this. The tickets still do not fix it: 08 grows the corpus only "where 07 needs coverage", which is circular.

**M20-12**

- [V] `chronicle-parser/src/tests.rs` is 3,761 lines with 143 `Dialect::ansi()` calls. All of them move or are rewritten in 12.
- This confirms 12 is the largest mechanical ticket in M20.

### Per-ticket notes

**03 (revise, Medium).**

- Its slice and second done-when bullet ("a test dialect adds one statement, one clause and one infix form") repeat 11's done-when. That is duplicated work and two tests for one property.
- Keep in 03: porting Postgres, Snowflake and SQLite; gating `::` and `$`; removing inherited forms; the lexical enums; the deletion.
- Its Notes say every ported construct stays `DialectSyntax` until 07. That is correct, and it means 03 has no user value on its own except the gating. Accept that.

**04 (keep, after 10, Low).** `Registry::with` and `chronicle_cli::run` take the `Dialect` that 10 moves into authoring. Done before 10, it is rewritten. Add "Blocked by: 10", or say that its imports change in 10.

**05 (split, Medium).** The source set is needed by M21-01, which lists 05 as a blocker. Mapped spans first serve M27 placeholders, M31 strings and dynamic SQL (later). Designing the span-mapping model now, with no real producer, risks the wrong shape: piecewise maps versus placeholder tokens versus embedded sources.

- 05a, the source set (disk and in memory), stays in M20.
- 05b, mapped spans, moves to M27-03 (placeholders), its first producer.
- Drop the mapped-span bullet from M20's done-when.

**06 (split, High for size).** One ticket holds:

- every core clause;
- DML, DDL and `MERGE`;
- constraints;
- `GRANT`, `REVOKE` and `COMMENT`;
- `Wildcard`;
- five beyond-ANSI shapes;
- the `Extension` shape;
- statement effects;
- operator identity;
- written equality and hashing;
- `Visit`, `VisitMut` and `Display` with round-trip re-parsing.

That is a milestone. Split it into:

- **06a** query core: the select list, expressions with operator identity, `WHERE`, `GROUP BY`, `HAVING`, `ORDER BY`, `LIMIT`, `DISTINCT`, joins, set operations and `Wildcard`. This replaces 13's interim counts.
- **06b** DML, DDL, constraints, access and comment statements, and statement effects.
- **06c** `Visit`, `VisitMut` and `Display` with round-trip tests.

Defer the `PIVOT`, array-to-rows and path-access shapes until a dialect lowers them. No built-in dialect parses them today, so a shape designed now has no example (D23 lists them as building blocks, not as M20 work).

Two dependency fixes:

- Its done-when ("lowering every case of the ... Postgres corpora never panics (08 ...)") needs 08, but 06 has no `Blocked by`. Add it, or reword.
- It should follow 15's depth rule (below).

**07 (split, High).** The slice says every Postgres construct ANSI lacks "parses through a Postgres hook and lowers". But the parsing of `DISTINCT ON`, `ILIKE`, `RETURNING`, `ON CONFLICT`, subscripts and `COMMENT ON` is not in 03, which only ports *existing* rules. So the largest user-visible work in M20, new Postgres syntax, is hidden inside a lowering ticket. Split it into:

- **07a** `LowerHook`, `Lowering` and the one-registration rule, proved on one construct (Snowflake `QUALIFY` lowering to the core block).
- **07b** Postgres syntax hooks driven by a real corpus (see 08), parsing first.
- **07c** Postgres lowering for 07b's constructs.

Defer the content of the `Extension` *declarations* ("inputs, output columns and how each derives, names added to scope, row behaviour") to M22, where the binder is the only reader. Until then, an `Extension` lowers to a node counted as `NotChecked`, owned by the dialect. That is honest under R15 and does not freeze a vocabulary before it is used. It is the same reasoning as D90's own "the vocabulary grows by real cases".

**08 (revise, High, start now).** This is the ticket that turns M20's exit from "hooks exist" into "Postgres works".

- Make it own an **external Postgres corpus**: for example pg_dump output of public schemas, dbt `target/run/` from M22-01's project, and a selection of the Postgres regression tests.
- Record a measured baseline, and set an **M20 exit floor** (a parse rate and a lowering rate) in M20's done-when.
- Take 14's `upstream_dialect` line, and say so in both tickets.
- 08 is unblocked (it needs only 01, which is done), and it guards 12. Do it before 10.

**10 (revise, Medium).**

- Move the "no `.extends` parses nothing" check to 12, as shown above.
- Make 10, D21, D90 and the M22 spec agree on exactly what the binder receives: `NameRules` (with quoting), `Words` for reserved checks, and `BindingOptions` from M22.
- Consider folding 16's `at_end` and `bump`-at-end-of-input into 10, since 10 rewrites `ParserApi` over `&mut Parser` anyway. That is one change instead of two.
- The note "do it in steps that each leave every test passing" is good. Make the three steps three commits in the done-when, so a half-done 10 is still shippable.

**11 + 12 (merge and re-slice, Medium).** 11 builds every place (clause slot, atom, prefix, infix, table factor, join, query term) and the shape contracts with test hooks, and only then does 12 write ANSI on them. Building all the abstractions before their first real user is the risk D90 itself warns about. Instead, slice the merged ticket by place:

- "statement place + ANSI statements";
- "query term + ANSI `SELECT` with its slot set";
- "expression atoms and prefix forms + ANSI primaries";
- and so on.

Each slice adds one place, ports ANSI's constructs at it, and moves their tests. Each leaves the corpus unchanged. Three more fixes:

- The `GO` batch-separator test (11) serves T-SQL, which is on no roadmap. Keep separators typed, but test them with `;` and a test-only separator. Drop the T-SQL framing.
- Add a performance done-when: the Criterion parse benchmark stays within an agreed margin of today. [I] Dynamic dispatch on every clause and atom can cost real time, and nothing guards it.
- After 03 and 07, no dialect will use the shape contracts' option (i) unless a hook emits core kinds. Keep the contracts, but write them for the kinds ANSI actually emits.

**13 (keep, do first).**

- Add the `not_checked.rs:93` test to Touches.
- Make the "every significant token is inside a lowered or a not-checked part" invariant **permanent**, run over every corpus. It is the cheapest guard D2 and R15 can have, and it protects 06, 07 and M22 too.

**14 (revise to docs-only).** Keep the README and roadmap wording and the dated numbers. Remove the code change, which 08 owns.

**15 (revise, Medium; order before 06).** "Find every recursion ... choose one rule" leaves the design open, and it runs before 06 creates the recursive AST.

- Recommend deciding now: **same-level, left-associative chains are built flat** (one n-ary node: operands plus operators) in the CST and AST. Depth is then bounded by real nesting, which `MAX_DEPTH` already caps. Every later walker (views, lowering, `Drop`, equality, visitors, the binder, the language server) inherits the bound without becoming iterative.
- Reject a plain depth cap on chains. [I] Generated SQL from ORMs and BI tools has `OR` or `IN`-like chains of thousands of terms, and a 256 cap would reject valid SQL.
- Keep iterative printing as a backstop.

**16 (revise order).** Several parts need to be in place before 11 adds recursive places:

- `at_end`;
- erroring `bump`;
- the unregistered `node::<H>`;
- depth accounting in `wrap`.

The spec says "16 follows 10" but does not order it against 11. Make it "Blocked by: 10; blocks: 11", or fold it into 10. The "kinds run out" bullet (u16, about 65,000 kinds) is near-theoretical but cheap. Keep it as a typed build error.

### M20 as a whole

- **Critical path.** Postgres value arrives only after 10 → 16 → 11 → 12 → 03 → 07, six tickets. Five of them each say results are "unchanged". [V] The D90 choice "slot set keyed by hook type" (`.clause::<AnsiSelect>`) makes Postgres clause additions genuinely depend on ANSI being hooks (12). So the order is forced for clause-level syntax. **Statement-level Postgres hooks** (`COMMENT ON`, `CREATE EXTENSION` and the like) can be written right after 10 on the existing statement place. Let 07b start there, in parallel with 11 and 12.
- **Frontier mechanics.** `docs/agents/issue-tracker.md` says the frontier is "first by number wins". With 13, 14 and 15 having empty `Blocked by` lines, a frontier scan picks 04 and 05 before 13 and 14, which the spec says go first. Either renumber the priorities or record them in a way the frontier reads. Low, but it is the kind of drift that makes a plan say one thing and do another.
- **Missing:** a ticket for **Q2, the lexical reference for ANSI**, which roadmap.md says is due "before M20 ends". No M20 ticket covers it.

## M21 Project description

M21 is the best-shaped milestone: a tracer (01), then widening tickets. It depends only on M20-01 and M20-05, **not** on the re-layering, so it can run alongside M20-10 to 12. Say so in the M21 spec and the roadmap: today the roadmap reads as strictly sequential. [V] `chronicle-m21-project/issues/01-...md` is blocked only by m20-base/01 and m20-base/05.

**01 (revise, Low).**

- Its Out-of-scope still says "upstream projects (05)". There is no M21-05: it moved to M22-13 ([V] M21 spec Notes).
- `rayon` (D84) is approved but has no measured need. Add it when a benchmark shows that parsing a project is slow. It also complicates deterministic output ordering.
- The "same findings for any file order" bullet holds trivially before cross-file binding. Keep it as a regression guard.

**02 (keep).** The specificity rule and its tie error are well thought through. The "unmatched file is ANSI, one finding per file" rule is good UX.

**03 (revise, Medium).** D50 means "nothing assumed": once `default_schema` is gone, **`--project FILE` with no `chronicle.toml` has no layer at all**. In single-file mode, `CREATE TABLE t; SELECT * FROM t` then has unqualified keys on both sides. The ticket does not say whether they match (as unqualified names), or whether everything becomes `Unknown(NoSource)`. The README's only working example (`README.md:37-49`) runs in this mode.

- Add a `--search-path` flag, or a stated rule for runs without a description.
- Give "state the search path" a concrete fix: the TOML line to add, with the dialect's conventional schema *suggested*, not assumed.

Other points:

- The `pg_catalog` function test comes before functions exist (M23). Test it with a table in a dialect-declared, always-searched schema instead.
- "Records which layer filled each level, for explain" has its consumer in M30. It is cheap, so keep it, but as a field, not a feature.
- [V] Touches lists `key.rs` and `bind.rs`. `default_schema` and `SessionDefault` also appear in `chronicle-catalog/src/memory.rs`, `change.rs`, `chronicle-binder/src/suggest.rs`, `error.rs` and the three dialects. The grep in the done-when catches these. Low.

**04 (keep).** Small. It could merge into 01, but separate is fine.

## M22 Binding a project

The milestone delivers the core user value: unknown columns across a project. Its spec is coherent, but its internal order and the ticket sizes need work.

**Dependency defects [V, from the `Blocked by` lines and ticket text]:**

- **07 ↔ 08 cycle.** 07's done-when needs "view columns derived, including ... `*` (with 08)" and "its `*` was expanded at creation". 08's Touches say "inside a view, expansion timing follows the dialect's re-resolution policy (D13, 07)". Neither blocks the other. Resolve it: 08 does plain `*` (blocked by 06 and 09), and 07 is blocked by 08 and owns view-time expansion.
- **03 and 05 use 09's states without being blocked by 09.** 03 uses `Conflicting` and `Unknown(DependsOn)` ("09 supplies the states"). 05 has "a column of a relation whose columns are not all known is not an error (09 gives the state)". Move 09 directly after 02, and block 03, 05 and 08 on it.
- **02 needs M20-10**, which changes the binder's inputs (the M22 spec Notes say "M20-10 makes the change"), but its `Blocked by` names only M20-06 and M21-03.
- **`BindingOptions` has no owner.** M20-10 says it "arrives with its first option in M22". 05's done-when needs alias visibility "follows the dialect", but its Touches never create the type in `chronicle-language`. Add that to 05.

**Size and scope:**

- **09 certainty core (split, High).** This is foundational and large:
  - `Certain<T>` with three states;
  - six typed reasons with owners;
  - provenance;
  - `Complete | AtLeast`;
  - partial facts;
  - propagation;
  - output ranking and a coverage number.

  Split it into:
  - **09a** `Certain<T>`, reasons, `Complete | AtLeast` and `DependsOn` propagation. This must come first.
  - **09b** summary ranking, counting by construct, and the coverage number.

  Provenance "observed (source, time)" has no producer until M28. Keep the enum, but only the variants M22 can produce (inferred, built in), and add `Observed` in M28.
- **03 any order (split, Medium).** Five concerns:
  - cross-file binding in any order;
  - statements in order within a file, plus `Drop`;
  - temporary tables;
  - duplicate definitions (D34);
  - schema changes outside migrations (D89), plus the migration-folder skip.

  Make it **03a** cross-file plus in-file order, **03b** temporary tables and `CREATE OR REPLACE`, **03c** duplicates and D89 (after 09).
- **11 operator tree (defer to M24, Medium).**
  - Its user-visible output in M22 is nil: M22's slice and README aim 1 are about names.
  - Its consumers are M24's derived properties and lineage, and third-party planners (D14).
  - Designing the IR now, before the consumer, fixes it early. Moving it to M24 ticket 3, "Derived properties from the operator tree", puts it next to its first reader.
  - Remove "every query has an operator tree" from M22's done-when.
  - Keep 06's "column derivation" (lineage inputs), which is cheap in the binder walk.
- **12 checks mechanism (revise, Medium).**
  - The spec says it "can start after 02". Make it the **next ticket after 02 and 09a**, so that every later M22 rule (`unknown-column`, `defined-twice`) is written once, as a rule.
  - Defer **fix blocking (D63)** to M26. Its first real use is data-safety rules, and the test here uses invented rules.
  - Settle Q3 (the crate's name) inside this ticket, not before it.
- **13 upstream projects (defer, Low).** A real need for multi-project shops, but not for a first user checking one dbt project. Put it last in M22, or move it to M29 next to published declarations (D51), so both forms of upstream are designed together.

**01 research (keep, start now).** It is unblocked and research-only. Its output (what dbt's Postgres output actually contains) should drive 08's corpus and 07b's Postgres syntax list. Starting it during M20 costs nothing and de-risks M22's done-when and the choice of beachhead.

## Later milestones (specs)

**M23 Types (keep).**

- The best user-value milestone after M22: type mismatches, invalid literals and `GROUP BY`.
- Ticket 5 ("Postgres built-in functions as catalog entries") needs an explicit **generation strategy**, a script over `pg_proc`, `pg_operator` and `pg_cast` from a pinned Postgres version that emits declarations. Postgres has thousands of functions, and hand entry is unworkable for one person [I].
- D90 fixes the forms (signature type, rule kinds) before the first built-in is written. Accept them as defaults that M23 ticket 1 may revise with a *Replaces* line, not as constraints.

**M24 Catalog (split, High for size).** It has 11 tickets across four concerns:

- the store and property definitions (1, 2, 6, 7);
- derived properties and lineage (3, 4, plus the operator tree from M22-11);
- views (5, which repeats M22-07's view policies; dedupe by having M22-07 own Postgres's policy and M24-5 own materialised views only);
- adoption: acceptances, assertions, baseline and ratchet (8 to 10).

Two moves:

- **The adoption tickets move up**, right after M22-12. A team adopting Chronicle in CI needs a baseline and `expect(...)` before it needs a property store. None of them needs derived properties. Their only catalog dependency is a stable finding identity.
- Ticket 11 (planner door check, D14) is good hygiene with no user value. Keep it last.

**M25 Outputs (split, pull forward).**

- `json` and `sarif` are a day or two each and unlock CI code scanning, the most common way a linter-type tool is adopted. Put them right after M22-12, with build identity (ticket 1) reduced to the fields that exist then.
- `parquet` (a feature flag, plus dependency approval) and `markdown` stay later.

**M26 Lint (keep).**

- The guard move ("under `ansi`, `DROP TABLE IF EXISTS t` becomes a syntax error") is correct to ANSI but hostile to users when `ansi` is the default dialect. Most users will meet it before they set a dialect.
- Recommend a dialect-not-stated note on the error ("this is valid in postgres, snowflake, ...; set the engine's dialect") rather than a bare syntax error.
- Eleven tickets is large but parallelisable, and it sits on top.

**M27 Migrations (revise, Low).** The done-when says "Q1 is decided before this milestone starts", but the Q1 research is ticket 6, last. Make it ticket 1, or move it to a pre-M27 research ticket.

**M28 Connect (keep).** Coherent. Its tickets 2 (retrieval queries) and 8 (statistics) depend on M24's property definitions, as the roadmap says.

**M29 Inspect (keep, low priority).** Absorb M22-13 if it is deferred. Fine as written.

**M30 Language server (reorder).**

- Today it sits after M29. It needs only M22 (findings), plus M20-15 (no abort) and M22-10 (partial binding). Both are already scheduled.
- It is the most "felt" feature for the analytics-engineer user (README "Who uses it"), and it tests D9 (taint, don't stop) and the speed of the whole pipeline in practice.
- Recommend placing it after M23 and before M24.

**M31 Across engines (split).**

- The second full dialect is the only real test of D90's claim that dialects are cheap (README aim 5), and of "everything above lowering is written once". Today it is bundled with federation and strings-as-SQL at the very end.
- Split "choose and build a second dialect" (Q4) out, and schedule at least its corpus and parse half during M22 or M23. Snowflake already exists partially (`chronicle-dialects/src/snowflake.rs`) and has 29 accepted upstream cases. The previous panel raised the strategy; the ticket-level fix is this split.

**Later (revise, Low).** Add fuzzing (grammar-aware, plus a differential oracle against libpg_query). M20-15 defers fuzzing "to later", but `chronicle-later/spec.md` does not list it ([V] grep: "fuzz" appears only in M20-15).

## Cross-ticket findings

| # | Finding | Severity | Evidence | Recommendation |
|---|---|---|---|---|
| X1 | M20's exit can be met by a 2-line corpus; no external corpus or floor exists | High | [V] `corpus/postgres.jsonl` 2 lines; M20 spec done-when; 08 "where 07 needs coverage" | 08 owns an external corpus, a baseline and a floor; start now |
| X2 | New Postgres parsing is hidden inside a lowering ticket | High | [V] 07 slice ("parses through a Postgres hook and lowers"); 03 ports only existing rules | Split 07; statement-level Postgres hooks start right after 10 |
| X3 | M22 dependency cycle 07 ↔ 08; 03 and 05 use 09 without the blocker; 02 lacks M20-10 | Medium | [V] ticket text quoted above | Order 02 → 09a → 12 → 03a/05 → 06 → 08 → 07; fix the `Blocked by` lines |
| X4 | 10's done-when cannot pass before 12 | Medium | [V] `grammar/select.rs:26`, `query.rs:64`; 10 "ANSI's grammar stays in the parser until 12" | Move the no-base check to 12 |
| X5 | What the binder takes: D21, D90 and the M22 spec say `NameRules + BindingOptions`; 10 says `NameRules + Words`; the code also uses lexical quotes | Low-Medium | [V] `decisions.md:32`, `:53`; 10 Touches; the binder's `dialect.is_reserved_as_name`, `dialect.lexical()` | One sentence in D21: name rules (with quoting), words, binding options |
| X6 | Designing for distant consumers: mapped spans (M27), `Extension` declarations (M22), operator tree (M24), provenance `Observed` (M28), fix blocking (M26), `GO` (none), the `PIVOT` shape (none) | Medium | ticket text | Move each to the ticket of its first consumer |
| X7 | Duplicated work: 14 and 08 (`upstream_dialect`); 03 and 11 ("test dialect adds statement, clause, infix"); M22-07 and M24-5 (view policies) | Low-Medium | [V] ticket text | Keep each in one ticket and cross-reference it from the other |
| X8 | 15 runs before 06 but 06 creates the recursive AST | Medium | [I] the AST holds no expressions today (`lower.rs:408-433`) | Decide flat n-ary chains in 15; block 06 on 15 |
| X9 | 16 is not ordered before 11, which adds recursive hook places | Medium | M20 spec Notes; 16 Notes | 16 blocks 11, or fold it into 10 |
| X10 | Adoption features (json/sarif, baseline, acceptances, LSP) come after structural milestones | Medium | roadmap order M24, M25, M30 | Pull json/sarif and baseline/acceptances to after M22-12; LSP after M23 |
| X11 | The frontier rule ("first by number") contradicts the spec's priority (13 and 14 first) | Low | `docs/agents/issue-tracker.md`; M20 spec Notes | Encode priority (blockers or a `Priority:` line) |
| X12 | `--project` without `chronicle.toml` undefined after M21-03 | Medium | M21 spec Notes ("keeps working"); M21-03 removes all defaults | Add `--search-path` or a stated rule |
| X13 | Missing tickets: Q2 lexical reference (due in M20); fuzzing in later; the consistency pass the previous panel listed (`#[non_exhaustive]` on 3 enums, `Expectation::Named` vs design.md's "no prose fallback", the CLI `about` text) | Low-Medium | [V] grep of the tickets: no hits for `non_exhaustive`, `Named` or `fuzz` outside 15 | Add M20-17 (Q2) and M20-18 (consistency pass, with a CI grep); add fuzzing to later |
| X14 | Capacity: 13 open M20 tickets, 4 in M21 and 13 in M22, with about 60 more titled after them. 06, 07, 12, M22-03 and M22-09 are each multi-week | High (strategic) | ticket count | Split the large tickets; defer per X6; set the M20 exit by corpus rate, not by "every construct" |

Ordering I would propose for the next stretch, for one developer. It is the critical path to "a user checks a dbt Postgres project for unknown columns":

1. M20-13, M20-14 (docs), M20-08 (external corpus and floor), M22-01 (research, in parallel)
2. M20-15 (flat chains), M20-05a (source set)
3. M20-10 (with 16 folded in), then M21-01 → 02 → 03 → 04 in parallel with M20-06a
4. M20-11+12 by place, M20-07a, M20-07b (statement-level Postgres hooks first), M20-03, M20-07c
5. M22-02 → 09a → 12 → 03a → 05 → 06 → 08 → 07 → 04 → 10 → 03b/03c → 09b; then json/sarif and baseline

## Top 10 recommended changes to the ticket set

1. **Rewrite M20-08 as the M20 exit gauge** and start it now: an external Postgres corpus (pg_dump, dbt `target/run/` from M22-01, regression-test SQL), a recorded baseline, and a parse and lowering floor written into M20's done-when. Take 14's `upstream_dialect` change into it, and make 14 docs-only.
2. **Split M20-07** into 07a (the `LowerHook` and `Lowering` mechanism on `QUALIFY`), 07b (new Postgres syntax hooks, statement-level ones starting right after 10) and 07c (Postgres lowering). Defer the content of `Extension` declarations to M22, and lower to a counted `NotChecked` `Extension` until then.
3. **Split M20-06** into 06a (query core plus expressions), 06b (DML, DDL, constraints, effects) and 06c (visitors and `Display`). Drop the `PIVOT`, array-to-rows and path-access shapes until a dialect needs them. Block 06 on 08 and 15.
4. **Decide M20-15's rule now**: flat n-ary nodes for same-level, left-associative chains, so depth is bounded by `MAX_DEPTH`. Run 15 before 06, and keep iterative printing as a backstop. No low cap on chain length.
5. **Fix M20-10's text.** Move the "no `.extends` parses nothing" check to 12. State exactly what the binder takes, in D21, D90, 10 and the M22 spec alike. Fold 16's `at_end`, erroring `bump` and unregistered-kind error into 10, or make 16 block 11.
6. **Merge M20-11 into M20-12 and slice by place** (each slice: add a place, port ANSI at it, move its tests). Drop the `GO` framing, and add a Criterion performance guard to the done-when. Trim 03's duplicate "test dialect adds statement, clause, infix".
7. **Split M20-05.** Keep the source set in M20, since M21-01 needs it. Move mapped spans to M27-03 (placeholders), their first producer, and remove the mapped-span bullet from M20's done-when.
8. **Re-order M22 and fix its blockers.** 02 (plus a blocker on M20-10) → 09a (`Certain<T>`, reasons, `Complete | AtLeast`, propagation) → 12 (checks mechanism, without fix blocking) → 03a/05 (05 owns creating `BindingOptions`) → 06 → 08 → 07 (this breaks the 07 ↔ 08 cycle). Split 03 into three. Defer M22-11 (operator tree) to M24-3, and M22-13 (upstream) to the end of M22 or to M29.
9. **Pull adoption forward.** After M22-12: `--format json` and `sarif` (from M25), and acceptances plus the baseline and ratchet (from M24-8 and M24-10). Move M30 (language server) to after M23. Split M24 so the store, lineage and views (deduplicated with M22-07) stay together.
10. **Add the missing tickets and fix the small defects:**
    - **New tickets:**
      - M20 Q2 (lexical reference);
      - a consistency-pass ticket (the 3 `#[non_exhaustive]` enums, `Expectation::Named`, the CLI `about` text, with a CI grep);
      - fuzzing and a libpg_query oracle in `chronicle-later`;
      - an early "choose and parse a second dialect" ticket split from M31.
    - **Defects to fix:**
      - M21-03 must define `--project` without `chronicle.toml` (a `--search-path` flag);
      - remove M21-01's stale "upstream projects (05)";
      - add the `not_checked.rs:93` test to M20-13's Touches, and make its token-coverage invariant permanent;
      - make M27's Q1 research its first ticket;
      - encode priority so the frontier picks 13 and 14 before 04 and 05.
