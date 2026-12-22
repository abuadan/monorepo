# Reviewer B: M20-16, M20-15, M20-08

Scope: the uncommitted diff in the worktree `agent-a07a8e00ac8a96565` (base f6ee5b2), all three tickets, against each Done-when, Touches and Docs, the cited decisions (D43, D78, D86, D90, D91), conventions.md (R4, R8, R11, R13, R14, "point at code by name"), and the code.

Method: read the three tickets and their Answers; read the diff of the parser (`parser.rs`, `hook.rs`, `error.rs`, `input.rs`, `grammar/expr.rs`, `grammar/query.rs`, `grammar/name.rs`, `syntax/compile.rs`), the views, the CLI and invariants tests, the benchmark crate and every changed doc. Ran `cargo test --locked -p chronicle-parser hook` (28 passed). Ran the built `chronicle --check` over 200,000-term inputs of `JOIN`, `CROSS JOIN`, `CASE WHEN`, `IN (...)`, `a.a.a...`, `AND ... OR`, `UNION ALL`, `WITH` lists, function calls, `x IS NULL IS NULL ...`, `::int::int...`, `a[1][2]...`, `LIKE`, `<`, `^` and `-` chains. None aborted. Every failure was a typed error (`nesting_too_deep`, `non_associative_operator`, `unexpected_token`). Nothing was edited.

## Summary

The three tickets deliver their Done-when. I found no unsound depth accounting and no remaining stack-overflow path.

- **Depth accounting (15/16).** `enter_nesting` and `leave_nesting_by` pair on every path, including error returns, because `expr_bp_at_depth` and `parse_data_type` capture the result before giving the levels back. The flat-chain join through `reopen_last` is sound. The last event is always the `Finish` of the node `start_at` just built, and `chain` is reset to `None` whenever a postfix or non-chaining operator builds a newer node.
- **16's guarantees.** The hook guarantees hold as tested. The remaining weaknesses are wording: the design.md and hook.rs claims are stronger than the code (B1, B3), and `HookMadeNoProgress` now means two causes (B2).
- **08.** Correct but thin: the ratchet guards one case (B6).
- **Docs.** No `file:line` citations in changed docs. The only remaining doc finding is small (B7).

Top findings: B1 (overclaim "however carelessly written"), B2 (one error kind and wrong help for two causes), B3 (`debug_assert` is the only guard that no word reaches the tree unchosen), B4 (the boxed-`ParseError` fix has no pinned test), B5 (an unrelated-looking ticket 15 deviation line is wrong).

## Findings

### B1 (doc) the guarantees paragraph claims "however carelessly it is written", and the code stops less than that

- Ticket: 16. design.md "The parser engine", "The engine gives the same guarantees for every hook, however carelessly it is written: the parse ends…"; `hook.rs` module docs, same sentence.
- Evidence: the budget is spent only by calls that read or consume (`ParserApi::spend` in `at`, `at_end`, `at_bare_word`, `eat`, `bump*`, `name_path`, `wrap`, `expect_number`). `ParserApi::expected`, `node_self` and `node` do not spend. A hook looping `loop { let _ = p.expected(..); }`, or any pure-Rust loop, never ends. `a_hook_that_peeks_without_consuming_ends_with_no_progress` only shows the `at` path. design.md itself admits one gap ("A hook that recurses without opening a node is not counted"), which contradicts the headline.
- Why: ticket 16's Done-when says design.md "claims only what these tests show". "However carelessly" is not shown. A hook is Rust code and cannot be stopped from outside; what the engine guarantees is that every call that touches the parser ends the hook.
- Fix: reword to "a hook that misuses the parser is ended by its next call to it", and say a hook's own non-parser loop is not stopped. Optionally spend the budget in `node` and `expected` too (cheap, and they return values that are meant to be returned).

### B2 (error design, R9) one `HookMadeNoProgress` for two causes, with help text that is wrong for one

- Ticket: 16. `ParseError::hook_made_no_progress` (`error.rs`); `ParserApi::spend` (`hook.rs`).
- Evidence: the same kind and the same help ("its hook must consume the words it was chosen by") now cover (a) a hook chosen by its first words that consumed nothing and (b) a loop that called the parser 1,024 times at one position. The Answer says the help is "unchanged (pinned by `a_hook_that_consumed_nothing_keeps_its_code_and_wording`)". A hook author whose loop peeks forever is told to consume its first words.
- Why: the rust-error-handling lens: variants should say what to do. A caller matching on the kind cannot tell the stall from the spin, and the label ("chosen here, then nothing parsed") is also wrong for (b).
- Fix: a second variant, or a field, for the budget (`HookCalledTooOften { hook }`, own code and help), and keep the first unchanged so the pinned test stays. The Done-when says "ends with `HookMadeNoProgress`" for the peeking hook, so this needs the user's ruling; if the ticket wording stands, at least give the budget case its own help string.

### B3 (convention, R4) the "no word reaches the tree unchosen" guarantee for the core grammar is a `debug_assert`

- Ticket: 16. `Parser::bump` (`parser.rs`): `debug_assert!(false, "the grammar bumped the word ..")`, then `SyntaxKind::Error` in release; `build_tree` flush maps `TreeKind::Word` to `Error`.
- Evidence: about 40 `parser.bump()` call sites remain in `grammar/` (`name.rs`, `select.rs`, `engine.rs`, `expr.rs`, `statement.rs`, `query.rs`). The tests show none bumps a word on the corpus and test inputs; a path I did not reach could. In a debug build that would be a panic reached from SQL text. The Answer says the guarantee "is enforced by the `debug_assert` across the whole test suite".
- Why: R4 allows panics only for our own bugs, and this is one, but the guarantee then rests on test coverage and the release fallback is a silently wrong `Error` token. The ticket asked for the guarantee, not for an assert-based proxy.
- Fix: acceptable for this ticket, but say so in design.md ("the core grammar's calls are checked by a debug assertion; a hook's by a typed error"). Better, split `Parser::bump` so the non-word entry point cannot take a word at all, for example `bump_symbol` and `bump_literal` that start from a `Fixed(kind)`, leaving `bump` only in `bump_operator_part` and `bump_skipped` which match on `TreeKind`. That is a 10-line change and removes the assert.

### B4 (test gap) the `ParseError` boxing that makes 256 levels fit in Bazel's 2 MiB test stack has no pinned test

- Ticket: 16 (deviation), also 15. `ParseError(Box<Details>)` in `error.rs`.
- Evidence: the Answer says one nesting level took about 8.8 KB at `opt-level = 0`, so 256 levels would not fit before the box. `MAX_DEPTH` is 256. Nothing asserts the size of `ParseError` or that `MAX_DEPTH` levels fit a default thread stack; the margin is only exercised by `bazel test`, which is not part of `cargo test`. Cargo's dev profile uses `opt-level = 1`, so the cargo run could not show it either.
- Why: a later change that adds a local to a recursive production, or a hook that recurses through `wrap`, can silently push 256 levels past a test stack again, and the failure is a SIGABRT, not an assertion.
- Fix: a `const _: () = assert!(size_of::<ParseError>() == size_of::<usize>())`, plus a test that runs `MAX_DEPTH`-deep parentheses and prefix chains on a thread with a fixed, small stack (for example 1 MiB) so the margin is stated in code.

### B5 (doc) ticket 15's Answer says "Deviation: none", and ticket 16's Answer attributes the boxing to 15

- Tickets: 15, 16.
- Evidence: 15's Answer, "Deviation: none from the ticket. Beyond its list, the views' accessors changed". The views' API change is outside 15's Touches (open question 2). 16's Answer says the boxing "is M20-15's concern (no input aborts the process), done here because 16 could not go green without it".
- Why: the Answer is where a deviation is recorded; a reader of 15 will not find the boxing and will find "none". The ticket text asks for "any deviation from the ticket, with the reason".
- Fix: in 15's Answer replace "Deviation: none" with a two-item list (views' accessors replaced, `ParseError` boxed in 16), and in 16's keep the pointer.

### B6 (test gap) the Postgres ratchet guards a single case

- Ticket: 08. `corpus/postgres_accepted.txt` has one accepted ID, `expression_concat_chain`; `postgres.jsonl` has two cases.
- Evidence: the Done-when is met ("guarded by an accepted-list"). The ratchet compares IDs only, so editing a case's `sql` while keeping its ID changes nothing. `postgres_corpus_is_parsed_and_guarded` asserts only that the corpus and list are non-empty.
- Why: the guard is real but nearly empty; the roadmap's M20-14/19/20/21 tickets depend on it growing. Not this ticket's fault (it is out of scope to add cases).
- Fix: none required for 08. Optionally record each accepted case's `sql` hash beside the ID, as the upstream list may later; otherwise leave it. The update path accepts any value of the env var (`var_os(..).is_some()`), the same as the upstream test, so `=0` also rewrites the list; one line in the README would say so.

### B7 (doc, nit) `ParserApi::expected` says it "records" an error, and it only builds one

- Ticket: 16. `hook.rs`, "Record that `what` was expected at the next token, and return the proof to fail with"; the test `the_error_a_hook_fails_with_is_the_one_reported` says "Records two expectations".
- Evidence: `ParserApi::expected` calls `Parser::error`, which constructs a `ParseError` and records nothing; the error is reported when the hook returns it. The doc predates this diff but the diff rewrote the neighbouring lines.
- Fix: "Build the error for `what` at the next token, and return the proof to fail with."

### B8 (nit) `leave_nesting_by` uses `saturating_sub`

- Ticket: 15/16. `Parser::leave_nesting_by` (`parser.rs`).
- Why: it hides an unbalanced enter and leave instead of showing it. I traced every caller (`nested`, `ParserApi::wrap`, `expr_bp_at_depth`, `parse_data_type`) and each pairs correctly, so today it never saturates; a later mistake would be invisible.
- Fix: `debug_assert!(self.depth >= levels)` before the subtraction, or a plain `-=`.

### B9 (nit) `Expectation::AnyWord` reads "a word" for `bump_name`, which also takes a quoted name

- Ticket: 16. `expectation.rs`; `ParserApi::bump_name`.
- Evidence: `bump_name` accepts a `QuotedIdentifier` (its doc says so), and the failure says "expected a word". Cosmetic.
- Fix: `AnyName`/"a name" for `bump_name`, or word the display "a word or quoted name".

### B10 (nit) the benchmark's "file is gone" test is vacuous under Bazel and mentions the old name

- Ticket: 08. `snowflake_has_one_file_holding_every_case` builds the path from `CARGO_MANIFEST_DIR`.
- Evidence: under Bazel the file is not in the test's runfiles, so the assertion `!exists()` always holds there. Under cargo it is a real check.
- Fix: keep (see opinion 4); no change needed.

## Verdicts on the builders' open questions

1. **Roadmap marks no ticket done until archiving.** Right. The only roadmap change is removing the two "Known gaps" rows, which both tickets' Docs sections ask for. The gaps are fixed in the code, so keeping the rows would be wrong. No "done" marker is needed before archiving.
2. **15 removed `BinaryExpr::lhs/rhs/operator` and `SetOperation::left/right/operator`.** Accept. A flat n-ary node has no single right operand, so keeping them would return wrong answers silently, which R14 forbids (replace and delete in the same change). The builders checked there are no other consumers (a grep of `lhs()`, `rhs()`, `set.left` finds none outside the views' own tests). It is a public API change outside the ticket's Touches, so B5 asks for it to be written down as a deviation. Check `operands().count() == operators().count() + 1` holds for every `BinaryExpression` including `BETWEEN`: the invariants test asserts it for the chains it generates, and it passed.
3. **"Chain" not added to GLOSSARY.md.** Correct not to add it. GLOSSARY.md holds domain terms; "chain" is a parser/CST shape, defined in design.md ("Chains and depth"). If a home is wanted, the parser README's implementation-terms list is the right one, not the glossary.
4. **Leftover `snowflake_poc` mentions.** Both are justified. `snowflake_has_one_file_holding_every_case` is the test that the file is gone; `the_snowflake_poc_name_is_gone` is about the dialect's old name and belongs to an earlier ticket. "Nothing refers to it" in the Done-when means nothing reads it. Only change: B10's note that the first check is vacuous under Bazel.
5. **16 boxed `ParseError`.** Right fix, in the wrong ticket, and unpinned. A `Result<_, ParseError>` of one pointer is a good shape (R1/R3 are unaffected: fields stay private, the kind and span accessors are the same, `Clone + PartialEq + Eq` kept). It belongs to 15's "no input aborts" but 16 could not go green without it, so splitting it out would not be cleaner. Record it as a deviation in both Answers (B5) and pin it with a size and stack test (B4).

## Nothing found

- **Chain join.** `reopen_last` takes the previous `Finish` only when `chain` says the node built last was this level's. Postfix and non-chaining operators reset `chain`; right operands are parsed before `start_at`, so a join never reopens an operand's node. Tested for `+ -`, `AND`, `||`, `UNION EXCEPT`, and for mixed levels (`a + b IS DISTINCT FROM c`).
- **Set operations.** `a UNION b EXCEPT c` is one flat node, and `a UNION b INTERSECT c UNION d` keeps the tighter level as an operand. A level builds at most one new node per loop, so set-operation depth is bounded by the number of levels.
- **Error paths of depth.** A failed `enter_nesting` in a postfix or array-bracket loop returns after the captured result is given back (`expr_bp_at_depth`, `parse_data_type`), so depth is restored for recovery.
- **Other recursion.** 200,000-term `JOIN`, `CROSS JOIN`, `CASE WHEN`, `IN` lists, dotted paths, `WITH` lists, set operations and function-call sums all parse flat, with no abort.
- **Kind allocation.** `MAX_DIALECT_KINDS` is `65536 - CORE_END`, the exact room above `CORE_END`; the check runs before any conversion, so neither conversion can fail. `a_dialect_with_more_kinds_than_fit_fails_to_build` also shows an exactly-full dialect builds. `DialectError::TooManyNodeKinds` has its `Display`, `From` and parity-test entries.
- **`FoundToken::describe`.** Uses `Input::is_keyword` (reserved only), the same test the old `syntax_kind` used for a word, so error messages for found words are unchanged.
- **Docs.** No line numbers added; code cited by item name; `LEXING.md` "Where the code is today" and the parser README pipeline line match the code; the design.md known-gaps rows removed are exactly the two the tickets name. `snowflake_poc` appears nowhere outside the two tests above and archived tickets.
- **08.** `BUILD.bazel` ships `postgres_accepted.txt` as `compile_data`; `snowflake.jsonl` holds the three cases; the bench group is renamed and Postgres added; `corpus_report` reports both by their own dialects.
