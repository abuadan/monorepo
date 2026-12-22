# Chronicle doc review: M20-16, M20-15 and M20-08

## Pass 2: change review after the panel's fixes (main tree, against `HEAD` f6ee5b2)

Scope: the whole uncommitted diff in the main tree.

- **Docs:** design.md ("CST", "The parser engine", "What we take from sqlparser-rs…"), roadmap.md ("Known gaps"), `chronicle-lexer/LEXING.md` ("Where the code is today"), `chronicle-parser/README.md`, `chronicle-benchmark/README.md`.
- **Tickets:** the Answers of 16, 15 and 08; new Comments in 03, 06, 12 and 20; a new Touches bullet in 12.
- **Read for the checks:** D43, D86, D90 and D91; R4, R8 and R14; the fallbacks; ticket 14.

**Rules hold in every crate:** not run. The change adds no crate and edits no R-rule.

### P2-1. D90 promises progress without condition; design.md now limits it to the hook's calls (doc against decision; needs ruling)

- **decisions.md, D90, *The parser engine*:** the engine "gives every hook the same guarantees: progress, balanced events, exact spans, recovery at known starts".
- **design.md, "The parser engine":** "The engine gives the same guarantees for every hook, kept at the hook's calls to its `ParserApi` … a loop that never calls the parser, or calls only `node`, `node_self` or `expected`, is not stopped, and neither is recursion in the hook's own code."
- **Code:** `NO_PROGRESS_BUDGET` in `hook.rs` is spent only by the `ParserApi` calls that read or consume input. design.md is right, and D90's wording promises more than any hook API can deliver.
- **Also:** design.md adds guarantees that D90 does not list: nesting bounded through `wrap`, no silent kinds (`node_self`, `HookNodeNotRegistered`, `TooManyNodeKinds`), and a word's kind chosen by the grammar (D91). These don't contradict D90, but the decision no longer lists everything the design promises.
- **Fix (your ruling, since decisions win):** amend D90's list to "progress at the hook's calls to its parser, balanced events, nesting bounded through `wrap`, node kinds the dialect allocated, exact spans, recovery at known starts", with a *Replaces* line. Or keep D90 as the summary and accept that design.md qualifies it.

### P2-2. The parser README's chain timing is stale after 15 (claims match the code)

- **`chronicle-parser/README.md`, "Limits":** "A left-associative chain of 128,000 operators parses in about 2.4 s including printing; the O(n) wrap insert matters only above about 100,000 operators."
- **Code:** since 15, a same-level chain is one flat node. `Parser::start_at` inserts one `Start` event per chain, and each further operator joins it through `Parser::reopen_last`, which pops the last `Finish` in O(1). The quadratic case this sentence describes is gone for chains, and the 2.4 s figure was measured before the change.
- **Fix:** remeasure (for example with the 200,000-term test input) and say what remains O(n) per operator: a non-chaining operator, which also counts against the nesting limit. Or drop the sentence.

### P2-3. "until M20-14 maps each to its dialect" is wrong for three of the four files (claims match the code; written in pass 1's fix F7)

- **`chronicle-benchmark/README.md`, the upstream ratchet paragraph:** "the rest with `chronicle_dialects::ansi::dialect()` until M20-14 maps each to its dialect".
- **Ticket 14, Touches:** "`upstream_dialect` parses the Postgres file with `chronicle_dialects::postgres::dialect()` … this is the one line the numbers need". BigQuery, Databricks and Hive have no Chronicle dialect to map to.
- **Fix:** "the rest with `chronicle_dialects::ansi::dialect()`: Postgres until M20-14 maps it to its dialect, BigQuery, Databricks and Hive until they have dialects".

### P2-4. The views' "not an operand" rule reads as settled, but 06 records it as a gap (one purpose per document; nit)

- **design.md, CST, "Chains and depth":** "a part that is not an expression (the type of `x::int`, the subquery of `x IN (SELECT 1)`) is not an operand, so such a node has one operand and one operator."
- **Ticket 06, Comments (22 December 2026):** a subquery in expression position should get its own core kind and an `Expr` variant in the views, and the invariant tightens.
- **Fix:** end the design.md sentence with "until M20-06 gives a subquery in an expression its own kind; `::` until M20-20".

### Checked, not findings

- **Counts:** the Answers of 16, 15 and 08 give the current counts (629 passed in 43 binaries; Bazel 31 of 31).
- **No line citations:** no `file:line` appears in any changed text.
- **Constants:** `NO_PROGRESS_BUDGET` (1024) and `MAX_DEPTH` (256) match the text that cites them.
- **Names in the code:** `ExtensionContext`, `ParserExtension`, `node_self`, `at_end`, `NoProgress` and its causes all exist.
- **Departures:** LEXING.md's one listed departure names M20-12, and 12's Touches now lists it.
- **Citations of the panel:** the tickets cite `m20-16-15-08-panel/judge.md`, which exists in the same uncommitted change.
- **Blocker lines:** 06, 11, 12, 18 and 19 still name 08, 15 or 16. That is correct while those tickets are open; fix the lines at archiving (D69).
- **Upstream dialect:** `upstream_dialect` still maps Postgres to ANSI, as ticket 08 leaves to ticket 14.

## Pass 1: change review of the worktree before the panel's fixes (ruled and applied)

Scope: the uncommitted diff in worktree `agent-a07a8e00ac8a96565` against `HEAD` (f6ee5b2). It changes these docs:

- design.md ("CST", "The parser engine", "What we take from sqlparser-rs…")
- roadmap.md ("Known gaps")
- `chronicle-lexer/LEXING.md` ("Where the code is today")
- `chronicle-parser/README.md` (Pipeline, implementation terms)
- `chronicle-benchmark/README.md`
- the Answers of tickets 08, 15 and 16

Decisions read: D43, D78, D86, D90, D91. Rules read: R4, R8, R14 and the fallbacks.

Searches:

- the changed tickets' ids in all of `.scratch/`;
- every stale term in the Chronicle docs: `snowflake_poc`, `syntax_kind`, `lhs`/`rhs`, `node::<PragmaStatement>`, "classify";
- no `file:line` citation appears in any changed text.

Findings are ranked most serious first.

### F1. A doc claims more than the code does (16's Done-when: "design.md's guarantees paragraph claims only what these tests show")

- **design.md, "The parser engine":** "The engine gives the same guarantees for every hook, however carelessly it is written: the parse ends (… a hook that loops without consuming is stopped) … the stack is bounded by the nesting limit".
- **Code:**
  - `NO_PROGRESS_BUDGET` in `chronicle-parser/src/hook.rs` counts calls to `ParserApi` only. A hook looping in its own Rust, or calling `expected`, `node_self` or `node`, is never stopped.
  - Only `ParserApi::wrap` counts nesting. The same section's own bullet says so: "A hook that recurses without opening a node is not counted". That bullet contradicts the headline. It also leaves open the case 16's Goal names: a hook recursing through `p.expr()` once 11 adds it.
- **Fix:**
  - Drop "however carelessly".
  - Say "a hook that keeps calling the parser without consuming is stopped".
  - Say "a hook that nests through `wrap` is bounded by the nesting limit".
  - Give the same wording to the `hook.rs` module docs.
  - Record the recursion through `p.expr()` as 11's to close.

### F2. A word's tree kind is guaranteed only in debug builds (claims match the code; D91; R4)

- **design.md, "The parser engine":** "The core grammar consumes every word as a keyword or a name too".
- **LEXING.md, "Where the code is today":** "No known departures from the above."
- **Code:** `Parser::bump` stops a word only with a `debug_assert`. In a release build the word becomes an `Error` token, with no parse error and no grammar choice.
- **Fix (needs ruling):**
  - either state the enforcement (a debug assertion over the test suite);
  - or split `Parser::bump`, so that no entry point that takes punctuation can take a word, and drop the assert.

### F3. An extension can still give any token the `Keyword` kind (claims match the code; "No silent kinds")

- **design.md, "The parser engine":** "`bump` on a word fails with `WordWithoutKind`, and so does an extension's `bump`". The section describes the word-kind rule as complete.
- **Code:** the trait `ExtensionContext` in `chronicle-parser/src/extension.rs` declares `fn bump_keyword(&mut self)` with no `Result`. It takes the next token as `Keyword` whatever it is, punctuation and end of input included. `ExtensionContext` also has no no-progress budget.
- **Fix:** make `bump_keyword` fail on a non-word, as `ParserApi::bump_keyword` does. Or, since the `Rule` interpreter and its extensions go in M20-03, say in design.md's "Where the code is today (M20-10)" that the guarantees hold for `SyntaxHook`, not for interpreter extensions.

### F4. Which chains are flat: the ticket's rule against the design text and the code (15; needs ruling)

- **The 15 ticket, Touches:** "a chain of same-level, left-associative operators (`a + b + c`, …) is one flat n-ary node".
- **design.md, CST, "Chains and depth":** "an operator that builds its own node (a private kind, a three-operand form, `::`, a non- or right-associative operator) is not chained".
- **The 15 Answer:** "Deviation: none from the ticket."
- **Code:** `::` is left-associative, yet `is_chain_operator` in `grammar/expr.rs` does not chain it. A run of 300 casts gives `nesting_too_deep`, a typed error and no abort, so R4 holds.
- **Fix:** rule whether `::` and private-kind operators should chain. Either way, list the narrowing as a deviation in the 15 Answer.

### F5. A deviation is recorded in the wrong ticket (one purpose per document; the Answers)

- **The 16 Answer, "Deviations":** "`ParseError` now boxes its details … This is M20-15's concern … done here because 16 could not go green without it."
- **The 15 Answer:** says nothing about the boxing, and calls the views API change "Beyond its list" while also saying "Deviation: none".
- **Fix:** in the 15 Answer, list both the views API change and the boxing (with a pointer to 16) as deviations.

### F6. 08's "nothing refers to it" against the code (08's Done-when; needs ruling)

- **The 08 ticket, Done-when:** "`snowflake_poc.jsonl` is gone and nothing refers to it".
- **Code:** `snowflake_has_one_file_holding_every_case` in `chronicle-benchmark/src/lib.rs` builds the path `corpus/snowflake_poc.jsonl` to assert that the file is absent. Under Bazel, where the file is not in the runfiles, that check is empty. The 08 Answer acknowledges the mention.
- **Fix:** rule that a guard is not a reference and keep it, or drop the path check and keep only the id check.

### F7. The benchmark README is stale for Postgres (claims match the code; belongs partly to M20-14)

- **`chronicle-benchmark/README.md`:**
  - "The tests assert a small ANSI SQL and Snowflake smoke set" leaves out the new Postgres ratchet test.
  - "(Snowflake with `chronicle_dialects::snowflake::dialect()`, the rest with `chronicle_dialects::ansi::dialect()` until their dialects exist)" is no longer true for Postgres: the Postgres dialect exists, and 08 now uses it.
- **Code:** `upstream_dialect` in `chronicle-benchmark/src/lib.rs` still maps `postgres` to ANSI. The 08 ticket puts that out of scope, and the 14 ticket's Touches owns it.
- **Fix:**
  - Now: add the Postgres ratchet to the "tests assert" sentence.
  - Now: reword "until their dialects exist" to "until M20-14 maps each to its dialect".
  - In M20-14: change the mapping itself.

### Not findings (checked)

- **Blocker lines.** 06, 11, 12, 18 and 19 still name 08, 15 or 16 as blockers. That is correct while those three are `Status: open`. Fix each blocker line to "resolved and archived" when the three are archived (D69).
- **Stale names.** No stale `syntax_kind`, `lhs`/`rhs`, `node::<PragmaStatement>` or `Snowflake POC` text remains in the docs.
  - The `lhs`/`op`/`rhs` in `chronicle-parser/README.md` ("A homogeneous tree") is about fields the tree does not have, and stays true.
- **Roadmap rows.** The roadmap's two removed "Known gaps" rows are what the 15 and 16 Docs sections ask for.
- **"Chain" in GLOSSARY.md.** It is not a glossary term; design.md defines it. The panel's open question 3 covers it.
