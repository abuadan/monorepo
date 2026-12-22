# Reviewer A: Chronicle M20-16, M20-15 and M20-08

Scope: the uncommitted diff of the worktree `agent-a07a8e00ac8a96565` (`git diff HEAD -M` plus the untracked `corpus/postgres_accepted.txt`), reviewed against the three tickets' Done-when, Touches and Docs, the decisions they cite, `conventions.md` (R-rules, fallbacks, "point at code by name") and the code. Read-only. I read the parser, hook, grammar, views, benchmark and doc diffs. I ran `cargo test --locked -p chronicle-benchmark`, which passed. I built the CLI (`cargo build -p chronicle-cli`) and ran it, with an 8 MiB stack, on 200,000-term `UNION` chains, alternating `UNION`/`INTERSECT` chains, 200,000 `JOIN`s, 50,000 `BETWEEN ... AND` terms, and 300 `::int` casts, 100,000 nested `CASE`s and 100,000 nested calls. The first four gave a result or exit 0. The last three gave `nesting_too_deep`, never an abort. I did not re-run the full suites or Bazel.

## Summary

All three tickets meet their Done-when. I found no bug that makes a ticket's slice fail. The flat-chain rule is sound. `reopen_last` only pops a `Finish` that the chain node itself just pushed, and the `guard` closes any node left open by an error through `open`. The depth accounting is balanced, because each success of `enter_nesting` is paired with a count that the caller gives back on every exit. The hook guarantees (end of input, budget, `node`, `wrap` depth, kind allocation, word kinds) are each implemented and tested by kind and span.

The real weaknesses are around the edges of what 16 claims:

- **`ExtensionContext::bump_keyword` still guesses a kind (A1).** It is the one consuming call 16 left silent, and it accepts any token and calls it a keyword.
- **Extensions can still hang the parse (A2).** The no-progress budget covers `ParserApi` only.
- **The depth counter is paired by hand (A3).** `wraps: &mut usize` and `saturating_sub` can hide an imbalance.
- **The `ParseError` box has no guard (A4).** Nothing stops the stack-size fix from silently regressing.
- **Four test or doc gaps (A5 to A8).** The `DialectError` mapping, the `::` chain, the "Deviation: none" claim and the `snowflake_poc` file test.

Verdicts on the builders' five questions are at the end.

## Findings

### A1. bug / convention (R4, D91): `ExtensionContext::bump_keyword` consumes any token as a keyword, silently

- Ticket: 16 ("no silent kinds", "no guessed word kinds").
- Evidence: `rust/crates/chronicle-parser/src/grammar/engine.rs`, `impl ExtensionContext for ExtensionCx`: `fn bump_keyword(&mut self) { if !self.at_end() { self.parser.bump_as(SyntaxKind::Keyword); } }`. The trait is in `extension.rs`: `fn bump_keyword(&mut self);` returns `()`, while the new `bump` returns `Result`.
- Why it matters:
  - The answer says 16 changed `ExtensionContext::bump` because "it was another path for a word to reach the tree without the grammar choosing". `bump_keyword` is the same API hole in the other direction. An extension that calls it on `(`, a number or a string puts a `Keyword` kind on a non-word. At end of input it does nothing and returns, so a loop `while !cx.at_end() { cx.bump_keyword() }` is fine but `loop { cx.bump_keyword() }` spins.
  - `ParserApi::bump_keyword` makes the same call fail with `Expectation::AnyWord`, so the two hook APIs now disagree.
- Fix: make `ExtensionContext::bump_keyword` return `Result<(), ExtensionFailed>`, failing with `AnyWord` at a non-word (and at end of input), as `ParserApi::bump_keyword` does. Add a test by kind and span, as for `an_extension_that_bumps_a_word_fails_and_names_itself`. If the ticket wants extensions out of scope, say so in its Answer.

### A2. test gap / doc overclaim: nothing bounds an extension's loop

- Ticket: 16 ("A hook can hang the parser").
- Evidence: `ExtensionContext::at_end`, `at_symbol` and `peek`-style calls take `&self` (`extension.rs`) and cannot count. The budget `NO_PROGRESS_BUDGET` and `spend` are on `ParserApi` only (`hook.rs`).
- Why it matters: an extension that loops on `at_symbol` without calling `bump` hangs the parse, which is the exact failure the ticket describes. The design.md paragraph says "the same guarantees for every hook". Extensions are not `SyntaxHook`s, so the claim is literally true, but a reader will take it for the whole hook surface. The ticket gives no ruling that extensions are out.
- Fix: either give `ExtensionContext` the same budget (its read calls would need `&mut self`), or add one sentence to design.md "The parser engine" and the 16 Answer saying the extension surface keeps no progress budget, and name the ticket that closes it.

### A3. refactor (R14, `rust-data-types` lens): manual enter and leave pairing with an out-parameter, and `saturating_sub` that hides imbalance

- Ticket: 15 and 16.
- Evidence:
  - `grammar/expr.rs`, `expr_bp_at_depth`, `operators_after(.., wraps: &mut usize)`; `grammar/name.rs`, `parse_data_type` and `array_brackets(.., wraps: &mut usize)`.
  - `parser.rs`, `leave_nesting_by`: `self.depth = self.depth.saturating_sub(levels)`.
  - `hook.rs`, `wrap`: `enter_nesting`, `start`, `inner`, `finish`, `leave_nesting`.
- Why it matters: there are now three different pairing styles: the `nested(|p| ..)` closure, a `&mut usize` counter that the caller must remember to return, and explicit calls in `wrap`. Today each is balanced, and the paths I traced give the levels back on every early return. But a future `return` placed between `enter_nesting` and the giving-back would leak depth, and `saturating_sub` would hide a double give-back. Both fail silently as a wrong `nesting_too_deep`, and neither fails a test that does not push 256 levels.
- Fix: make `operators_after` return the number of levels it took, or put the count in a small guard type that `expr_bp_at_depth` and `parse_data_type` consume. Use plain subtraction guarded by `debug_assert!(levels <= self.depth)`.

### A4. test gap / convention (R4, R13): the `ParseError` box fixes a stack-size problem that no test holds in place

- Ticket: 16 (deviation) and 15.
- Evidence: `error.rs`: `pub struct ParseError(Box<Details>)`. The doc comment explains why. I found no `size_of` test (`grep size_of chronicle-parser` is empty). The reasoning in the 16 Answer is a measured stack figure (about 8.8 KB per level at `opt-level = 0`, 120-byte error), recorded nowhere but that Answer.
- Why it matters:
  - The depth limit's safety now depends on `Result<(), ParseError>` staying one pointer wide. Someone adding an inline field to `ParseError` (or returning `Result<_, (ParseError, X)>`) puts the fault back, and it shows only as an abort in the unoptimised Bazel test stacks.
  - The 15 Answer, which owns the stack work, does not mention the change.
- Fix: add a unit test `assert_eq!(size_of::<Result<(), ParseError>>(), size_of::<usize>())`, and a line in design.md (the nesting limit) naming the reason. Mention it in the 15 Answer too.

### A5. test gap (16): the `DialectError::TooManyNodeKinds` variant is checked only by the Display-parity table

- Ticket: 16, Done-when "a dialect with more hook kinds than fit fails `build()` with its error variant".
- Evidence: `syntax/hook_tests.rs` `a_dialect_with_more_kinds_than_fit_fails_to_build` tests `SyntaxError::TooManyNodeKinds`. In `chronicle-authoring/src/dialect.rs`, `TooManyNodeKinds` appears in the `From<SyntaxError>` arm and the `display_parity` table, which hard-codes `max: 65_446`. No test calls `Dialect::builder(..).build()` and sees `DialectError::TooManyNodeKinds`.
- Why it matters: the Done-when line says `build()` and the dialect is the user-facing type (R11, test errors by kind). A wrong mapping arm would not be caught. The literal 65,446 also breaks when `SyntaxKind::CORE_END` moves.
- Fix: one authoring test with more hook kinds than fit, asserting the `DialectError` variant; compute `max` from `SyntaxKind::CORE_END` instead of the literal.

### A6. doc: the 15 Answer says "Deviation: none" but the `::` chain is not flat and the views API changed

- Ticket: 15.
- Evidence:
  - The Answer's own text: "Beyond its list, the views' accessors changed".
  - design.md "Chains and depth" lists `::` among operators that are not chained, and the CLI run confirms it: 300 `x::int` give `nesting_too_deep`.
  - The ticket's rule says "a chain of same-level, left-associative operators … is one flat n-ary node".
- Why it matters: `a::int::text::...` is the kind of left-associative chain the rule describes, and 257 of them is an error where the ticket's wording promises a flat node. The builder's choice is defensible: `::` takes a type, not an expression, so the chain node has no operand to hold. But it is a departure from the rule as the ticket states it, and the Answer calls it none.
- Fix: list both under "Deviations, with reasons" in the 15 Answer, and state in design.md that 256 consecutive `::` casts is the limit. If a long cast chain should be flat, open a ticket.

### A7. test gap (15): set-operation chains and `JOIN`s are not in the 200,000-term runs

- Ticket: 15 ("every library layer").
- Evidence: the CLI test `every_mode_runs_a_two_hundred_thousand_term_chain_without_aborting` and the invariants test `a_two_hundred_thousand_term_chain_runs_through_every_library_layer_in_every_dialect` use `+`, `AND`, `||`, a parenthesised-`=` chain and a nested-`=` input. Set-operation chains are tested only at small sizes (`a_chain_of_set_operations_on_one_level_is_one_flat_node`, the views test).
- Why it matters: I ran 200,000 `UNION` and alternating `UNION`/`INTERSECT` terms through `--compile` and `--check` by hand and both exit 0, so the code is right. Nothing in the suite would catch a regression in `parse_set_expression`'s `chain` logic at that scale, and the Touches say "every recursion".
- Fix: add `SELECT 1 UNION SELECT 1 …` and the alternating form to `long_inputs()` in `invariants.rs` and to the CLI test.

### A8. nit (08): the `snowflake_has_one_file_holding_every_case` file-absence check

- Ticket: 08 ("`snowflake_poc.jsonl` is gone and nothing refers to it").
- Evidence: `chronicle-benchmark/src/lib.rs`, `snowflake_has_one_file_holding_every_case`, builds the path with `env!("CARGO_MANIFEST_DIR")` and asserts `!Path::exists`. The path is the only remaining mention of the file in code. `BUILD.bazel` sets no `rustc_env`.
- Why it matters:
  - The ticket says "nothing refers to it", and this does, as a negative check. Cargo makes it meaningful. Under Bazel the manifest dir is a relative path that probably does not resolve to the source tree, so the assertion is vacuous there (I did not run it under Bazel).
  - The content half (the three ids are in `snowflake.jsonl`) is what protects the merge.
- Fix: keep the id check, drop the path check. The compile-time `include_str!` of `snowflake.jsonl` already shows the merge. Rename the test `snowflake_holds_every_case_in_one_file`.

### A9. nit (16): wording and small leftovers

- `Expectation::AnyWord` prints "a word" (`expectation.rs`) while its doc and `bump_name` also accept a quoted name. Print "a word or a quoted name" or give the quoted case its own message.
- `Parser::bump` in a release build turns a word into an `Error` token after the `debug_assert!(false, ..)`. That keeps the tree lossless as designed, but means a core-grammar slip in release shows only as an `Error` token without a parse error. Consider reporting it as a `ParseError` through `self.report` in release.
- `infix_operators` in `chronicle-views/src/lib.rs` calls `run.clear()` after `std::mem::take(&mut run)`. The second is dead in that branch, and needed only for the empty-run case; move it for clarity.
- `HookMadeNoProgress`'s help text still says "its hook must consume the words it was chosen by", which is wrong for the budget case that now also uses it. The Answer records this and a test pins the wording; I would split the help in two rather than keep a message that is wrong in one of its two uses.

## The builders' five questions

1. **roadmap marks no ticket done until archiving.** Agree. The roadmap's "Built and verified" list is the place for archived tickets, and `Status: open` stays until the user rules. Removing the two "Known gaps" rows now is right because both tickets' Docs sections ask for it and the code no longer has the gap. Nothing else mentions 15, 16 or 08 as pending.
2. **15 removed `BinaryExpr::lhs/rhs/operator` and `SetOperation::left/right/operator`.** Acceptable, with a record. `lhs()` and `rhs()` return wrong answers on a flat node, and R14 forbids keeping them as shims. The workspace compiles with no other consumer. It is a public API change beyond the Touches, so the 15 Answer should list it as a deviation (see A6), and the ticket's Touches should name `chronicle-views`.
3. **"Chain" was not added to GLOSSARY.md.** Agree with leaving it out. "Chain" is an implementation term of the CST, like "Event" and "Trivia", which the parser README keeps ("These are implementation terms; Chronicle's domain terms are in GLOSSARY.md"). If it is recorded anywhere, put a "Chain" line beside them in `chronicle-parser/README.md`; design.md already defines it.
4. **leftover `snowflake_poc` mentions.** Leave `the_snowflake_poc_name_is_gone` in `chronicle-dialects/src/lib.rs`. It tests that the old dialect name `snowflake-poc` is not in the registry, which is dialect behaviour and not the corpus file. Trim the benchmark test as in A8, so that the ticket's "nothing refers to it" holds.
5. **16 boxed `ParseError`.** Accept, with conditions (A4). It is the right shape: private fields, no caller changes, R3 traits kept. But it changes a public type for a stack-size reason that only one test run measures, so add the size test and record the reason in design.md and in the 15 Answer.
