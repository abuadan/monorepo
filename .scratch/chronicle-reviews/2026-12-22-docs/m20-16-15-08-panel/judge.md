# Judge: Chronicle M20-16, M20-15 and M20-08 review panel

I checked every finding against the uncommitted diff of the worktree `agent-a07a8e00ac8a96565` (base f6ee5b2) and the files, using greps, the built `chronicle` binary and one throwaway program built outside the repository (in the session scratchpad) against the worktree's crates. I re-ran `cargo test --locked` from `rust/`: 621 passed, 0 failed, in 43 test binaries, which matches the Answers. I did not run clippy, `cargo doc` or Bazel. I edited nothing but this file.

## Must-fix before commit

### J1 (B1 + A2) UPHELD, must-fix. The guarantees paragraph claims more than the tests show

- Verified. design.md "The parser engine" says: "The engine gives the same guarantees for every hook, however carelessly it is written: the parse ends ..., the stack is bounded by the nesting limit". The `hook.rs` module docs say the same.
- The code stops less than that:
  - `ParserApi::spend` is called from `at`, `at_end`, `at_bare_word`, `eat`, `expect`, `eat_bare_word`, `expect_number`, `bump`, `bump_keyword`, `bump_name`, `name_path` and `wrap`.
  - `node`, `node_self` and `expected` do not spend. A hook that loops on those, or on its own Rust code, is never stopped.
  - Three paragraphs further down, design.md itself says "A hook that recurses without opening a node is not counted". That contradicts the headline claim that "the stack is bounded".
  - The extension surface (`ExtensionContext`) has no budget at all: `at_end`, `at_symbol` and `peek_text` take `&self`. "Every hook" is literally true, because an extension is not a `SyntaxHook`, but a reader will take it to mean every grammar a dialect adds.
- Why it is must-fix: it breaks a Done-when line of 16 as written: "design.md's guarantees paragraph claims only what these tests show".
- Fix, in both design.md and the `hook.rs` module docs:
  - drop "however carelessly it is written";
  - say the guarantees hold for every call a hook makes to its `ParserApi`, so a misused parser ends the hook at its next call; a loop that never calls the parser, or calls only `node`, `node_self` or `expected`, is not stopped;
  - state the stack bound as "through `wrap` and the core grammar's entry points";
  - add one sentence saying that string-named extensions (`ParserExtension`) keep no progress budget and that M20-03 deletes them.
  - Optionally, make `node` and `expected` spend too.

### J2 (judge, new) UPHELD, must-fix. `BinaryExpr::operators` loses the operator when the right side is not an expression

- Neither reviewer found this. I checked it by running the views over parsed SQL with the postgres dialect:
  - `SELECT x::int` gives `operands=1 operators=[]`;
  - `SELECT x NOT IN (SELECT 1)` gives `operands=1 operators=[]`;
  - `SELECT a + b` gives `operands=2 operators=["+"]`.
- Cause: `infix_operators` in `chronicle-views/src/lib.rs` keeps a run of tokens only when another operand follows it. In both trees the right side (`DataType` for `::`, `ParenthesizedQuery` for `IN (SELECT ..)`) is not an `Operand`, so the trailing run `::`, or `NOT IN`, is dropped.
- Why it is must-fix:
  - It is a regression this diff made in a public API. The `BinaryExpr::operator` that 15 deletes returned `::` for these nodes, and its replacement returns nothing.
  - The invariant that `invariants.rs` asserts, `operands().count() == operators().count() + 1`, is false for these trees. It passes only because the generated inputs contain none of them.
  - The views would read wrong without any error, which is what R14 and the Answer say the change avoids.
- Fix:
  - when an operand has been seen, `infix_operators` also emits a trailing non-empty run;
  - document on `BinaryExpr::operators` that a binary expression whose right side is a type or a subquery has one operand and one operator;
  - add a views test for `x::int` and `x IN (SELECT 1)`;
  - narrow the `invariants.rs` assertion to say what holds: `operators().count()` equals `operands().count() - 1`, plus 1 when the right side is not an operand. Or assert only the chain case explicitly.

## Should-fix now (before commit, all small)

### J3 (A1) UPHELD IN PART, should-fix. `ExtensionContext::bump_keyword` labels any token a keyword, silently

- Verified. In `impl ExtensionContext for ExtensionCx` (`grammar/engine.rs`), `bump_keyword` is `if !self.at_end() { self.parser.bump_as(SyntaxKind::Keyword) }`, and the trait method in `extension.rs` returns `()`. At `(`, a number or a string it emits a `Keyword` token. At the end of input it does nothing.
- `ParserApi::bump_keyword` fails with `Expectation::AnyWord` in both cases, so the two surfaces now disagree. 16 already widened its scope to `ExtensionContext::bump` for the same reason ("no silent kinds").
- Why "in part": the behaviour predates the diff. No built-in dialect registers an extension (`grep extension( chronicle-dialects/src` is empty), and M20-03 deletes `ParserExtension` (R14). The only caller is a test in `chronicle-parser/src/tests.rs`.
- Fix (cheap, recommended): make it return `Result<(), ExtensionFailed>`, failing with `AnyWord` at a non-word and at the end of input, as `ExtensionContext::bump` now does. Add one test by kind and span, and name it in 16's Answer. The alternative is one line in 16's Answer saying extensions keep this until M20-03 deletes them.

### J4 (A4 + B4) UPHELD, should-fix. Nothing pins the boxed `ParseError`

- Verified. `pub struct ParseError(Box<Details>)` in `error.rs`, and `grep size_of` over `chronicle-parser` and the facade's tests finds nothing. The reason is recorded only in the doc comment on `ParseError` and in 16's Answer.
- `rust/Cargo.toml` sets `[profile.dev] opt-level = 1`, so `cargo test` cannot show the `opt-level = 0` failure. Only `bazel test` would show it, and only as an abort.
- Fix:
  - add a compile-time check next to the type: `const _: () = assert!(size_of::<Result<(), ParseError>>() == size_of::<usize>());`;
  - B's small-stack thread test is optional, because the Bazel run at `MAX_DEPTH` is that test today.

### J5 (A6, doc half + B5) UPHELD, should-fix. 15's Answer says "Deviation: none"

- Verified. The same Answer says "Beyond its list, the views' accessors changed". 16's Answer says the `ParseError` box "is M20-15's concern", but 15's Answer does not mention it.
- Fix: replace "Deviation: none" in 15's Answer with a list:
  - the views' accessors were replaced (public API outside the Touches, which do not name `chronicle-views`), together with J2's fix;
  - `ParseError` was boxed under 16, for 15's stack bound;
  - `::` casts are not chained (J13), as a choice with its reason.

### J6 (B2 + A9, fourth bullet) UPHELD, should-fix, needs ruling. One `HookMadeNoProgress` for two causes

- Verified. `ParserApi::spend` builds `ParseError::hook_made_no_progress`. That error carries one help text ("its hook must consume the words it was chosen by"), one label ("chosen here, then nothing parsed") and one message ("the dialect's `{hook}` hook consumed no input").
- All three are wrong for the budget case, where the hook may have consumed tokens before it started looping. A caller matching on the kind cannot tell a hook that stalled from one that spun.
- 16's Done-when names `HookMadeNoProgress` for the peeking hook, so the variant name stays. The options:
  - **(a)** a typed field on the same variant, `HookMadeNoProgress { hook, cause: NoProgress::ConsumedNothing | LoopedInPlace }`, with its own help, label and message per cause. It keeps the Done-when name and the pinned wording of the first cause. **Recommended** (`rust-error-handling`, R9).
  - **(b)** a new variant with its own code, which changes the Done-when wording.
  - **(c)** keep one variant and give only the help text a second string. This is the smallest change, but the label and message stay wrong.

### J7 (A7) UPHELD IN PART, should-fix. No 200,000-term set-operation chain in the suite

- Verified. `long_inputs` in `chronicle/tests/invariants.rs` and the CLI test cover `+`, `AND`, `||`, parenthesised `=` and nested `=`. Set-operation chains are tested only at small sizes, while flattening them in `parse_set_expression` is new behaviour from 15. Both reviewers ran 200,000-term `UNION` inputs by hand, and they pass.
- B is right that `JOIN` is not a regression risk for 15, since 15 did not change how joins parse.
- Fix: add `SELECT 1 UNION SELECT 1 ...` and an alternating `UNION`/`INTERSECT` chain to `long_inputs` and to the CLI test's inputs.

## Nits

### J8 (A3 + B8) UPHELD, nit. `leave_nesting_by` saturates

- Verified. `self.depth = self.depth.saturating_sub(levels)` in `Parser::leave_nesting_by`.
- I traced `nested`, `ParserApi::wrap`, `expr_bp_at_depth` (which captures `operators_after`'s result before giving back `wraps`) and `parse_data_type`. Each is balanced today.
- Fix: `debug_assert!(levels <= self.depth)` before a plain subtraction. A's guard type, or having `operators_after` return its count instead of taking `&mut usize`, is optional. Revisit it when M20-11 adds places.

### J9 (A5) UPHELD IN PART, nit. No authoring-level test sees `DialectError::TooManyNodeKinds`

- Verified that only the parser test `a_dialect_with_more_kinds_than_fit_fails_to_build` builds a dialect that overflows.
- In authoring, the variant is covered by an exhaustive match and by the `display_parity` text table, which would catch a mapping arm to a variant with a different message.
- A's claim that the literal `65_446` "breaks when `CORE_END` moves" is REJECTED. It is only an argument to a test that compares display text.
- Fix: optional. A `Dialect::builder(..).build()` test that asserts the variant.

### J10 (A9, first bullet + B9) UPHELD, nit. `Expectation::AnyWord` prints "a word", but `bump_name` also takes a quoted name

- The variant is new in this diff, so the text can still change freely.
- Fix: print "a word or a quoted name", or give `bump_name` its own `AnyName`.

### J11 (B3 + A9, second bullet) UPHELD IN PART, nit now. The core grammar's "no unchosen word" rests on a `debug_assert`

- Verified. `Parser::bump` has `debug_assert!(false, ..)` and, in release, falls back to an `Error` token with no reported error. There are about 40 `parser.bump()` sites in `grammar/`.
- R4 is not broken, because this is our own bug. But design.md's "The core grammar consumes every word as a keyword or a name too" does not say how that is kept.
- Fix now: one clause in design.md, "checked by a debug assertion in the core grammar, and by a typed error for hooks".
- The type split B proposes belongs to M20-12 (see J15).

### J12 (B7) UPHELD, nit, pre-existing. `ParserApi::expected` says "Record", and the `Reported` doc says "was recorded"

- Neither records anything. `Parser::error` only builds a value.
- Fix: "Build the error for `what` at the next token, and return the proof to fail with", and reword the `Reported` doc to match.

### J13 (A8 + B10) PARTLY, nit, no change. The `snowflake_poc.jsonl` absence check

- Verified. `snowflake_has_one_file_holding_every_case` checks a path built from `CARGO_MANIFEST_DIR`. Under Cargo the check is real. Under Bazel it passes whether or not the file exists.
- A's "drop it" is REJECTED. It is the only test of the first half of that Done-when line, and "nothing refers to it" is about readers of the file, not a negative check.
- Fix: optionally, a comment saying the check is meaningful under Cargo only.

## Belongs to another ticket

### J14 (A6, `::` half) needs ruling: M20-03 and M20-20. A `::` chain is nested, not flat

- Verified with the CLI: `x::int::text` is two nested `BinaryExpression`s, and 257 casts give `nesting_too_deep`.
- `is_chain_operator` excludes it on purpose (its right side is a type, not an expression). design.md "Chains and depth" lists `::` as not chained. The ticket's rule names `+`, `AND` and `||`.
- M20-03 moves `::` out of ANSI's operator table, M20-20 makes `x::type` a Postgres hook, and M20-06 lowers "casts as written".
- Options:
  - **(a)** keep casts nested and bounded: no abort, and a typed error past 256. Record this in 15's Answer (J5) and give the cast hook its node shape in M20-20. **Recommended.**
  - **(b)** flatten cast chains now into a postfix-chain node. That shape would be redone when the cast becomes a hook.

### J15 (B3, the split) M20-12. Make an unchosen word impossible rather than asserted

- B's `bump_symbol`/`bump_literal` split is a sound idea. M20-12 rewrites the core grammar as ANSI hooks over `ParserApi`, which already returns a typed error for this, so the assertion goes away with that work.
- Fix: add a line to 12's Touches: "remove the `debug_assert` in `Parser::bump` with the grammar's move to hooks".

### J16 (A2, budget half) M20-03. No progress budget on `ExtensionContext`

- Adding one would turn its `&self` read calls into `&mut self`. M20-03 deletes the surface instead (R14).
- Fix: no code now. J1 adds a doc sentence, and 03's Touches already delete `ParserExtension`.

## Rejected

- **B6, the Postgres ratchet guards one case: REJECTED as a finding.** The Done-when asks for an accepted-list. The list has the one case that parses, and adding cases is out of scope (03, 19, 20, 21). Comparing ids only is how the upstream ratchet works too (D86). The `var_os(..).is_some()` point, where `=0` also rewrites the list, matches the upstream test. A README line is optional.
- **A9, third bullet, `run.clear()` in `infix_operators`: REJECTED.** The call is needed for tokens seen before the first operand, and it is harmless after the `take`.
- **A5's literal and A8's "drop the path check": REJECTED** (see J9 and J13).
- **B4's small-stack thread test: not required** (see J4).

## The builders' five open questions

1. **Roadmap done-marks wait for archiving: AGREE.** Both reviewers agree. Removing the two "Known gaps" rows is what both tickets' Docs sections ask for, and the gaps are closed in the code. The "Built and verified" entries come with archiving.
2. **The views API removal in 15: ACCEPT, with J2 and J5.** `lhs`/`rhs`/`operator` read wrong on a flat node, and R14 forbids keeping them as shims. No consumer exists outside the views' own tests. The replacement has to keep every operator (J2), and 15's Answer has to list it as a deviation (J5).
3. **"Chain" in GLOSSARY.md: LEAVE IT OUT.** GLOSSARY.md holds domain terms, and "chain" is a CST shape, defined in design.md "Chains and depth". If a home is wanted, add a "Chain" line to the implementation terms in `chronicle-parser/README.md`, beside Trivia and Event (nit).
4. **The `snowflake_poc` mentions: KEEP BOTH.** `the_snowflake_poc_name_is_gone` in `chronicle-dialects` tests the old dialect name, not the file. The benchmark's absence check is the only test of "`snowflake_poc.jsonl` is gone" (J13).
5. **Boxing `ParseError` in 16: ACCEPT, with J4 and J5.** It is the right shape: fields stay private, callers do not change, and the R3 traits are kept. 16 could not go green without it, so moving it into a separate change would not be cleaner. Pin the size (J4) and record it in 15's Answer (J5).

## Needs the user's ruling

- **J6**: how `HookMadeNoProgress` distinguishes its two causes. Options (a) a `cause` field (recommended), (b) a new variant, (c) a second help string only.
- **J14**: whether `::` chains flatten. Options (a) stay nested and bounded, recorded, shaped in M20-20 (recommended), (b) flatten now.
- **J3**, minor: fix `ExtensionContext::bump_keyword` now (recommended) or record it for M20-03.

## How each reviewer performed

- **A**: found the strongest code finding (A1), the missing set-operation guard (A7) and the authoring test gap (A5), and saw that `::` departs from the rule as worded. Weak spots: the `65_446` claim, and "drop the path check" (A8).
- **B**: strong on the doc claims. It found B1 (the `node`/`expected` gap), and B2's error-design point is the right framing. B also did the widest run of hand inputs. It missed A1 and A5.
- **Both** missed J2. Each checked that views chains count their operators, but neither tried a binary expression whose right side is not an expression. Both marks were honest, checked the code, and conceded what they had missed.

## Verdict

The three tickets meet their Done-when in substance. The depth accounting, the chain join through `reopen_last`, kind allocation and the 08 ratchet all hold up, and I found no remaining abort. Before commit, two things must change: the guarantees text (J1, which is a Done-when line) and the views' dropped operator (J2, a regression in public API). I recommend doing J3 to J7 in the same change: J6 after the user's ruling, and J5 updated with the J14 ruling. Everything else is a nit or belongs to M20-03, M20-12 or M20-20. After the fixes, re-run `cargo fmt --check`, `cargo test --locked`, clippy, `cargo doc` and `bazel test //rust/crates/...`.
