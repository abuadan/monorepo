# Reviewer B marks Reviewer A

Each A finding re-checked against the code in the worktree (greps, the built `chronicle` binary).

| A finding | Mark | Severity | Overlaps my B |
|---|---|---|---|
| A1 `ExtensionContext::bump_keyword` guesses a kind | AGREE | right (bug/convention) | none; I missed it |
| A2 nothing bounds an extension's loop | PARTLY | doc overclaim, not test gap | B1 |
| A3 manual enter/leave pairing, `saturating_sub` | AGREE | nit/refactor is right | B8 |
| A4 `ParseError` box has no guard | AGREE | right | B4 (and opinion 5) |
| A5 `DialectError::TooManyNodeKinds` only in the parity table | AGREE | right (test gap) | none; I missed it |
| A6 15 says "Deviation: none"; `::` not flat | PARTLY | doc is right; `::` part is a ruling question | B5 |
| A7 set-operation chains and `JOIN`s absent from the 200,000-term runs | PARTLY | test gap, low | none |
| A8 file-absence check in `snowflake_has_one_file_holding_every_case` | PARTLY | nit is right | B10, opinion 4 |
| A9 wording leftovers | AGREE | nit | B2, B7, B9 |

## Details

**A1 AGREE.** `ExtensionCx::bump_keyword` in `grammar/engine.rs` is `if !self.at_end() { self.parser.bump_as(SyntaxKind::Keyword) }`, and the trait method in `extension.rs` returns `()`. It labels any token, including `(` or a string, as a `Keyword`, and at end of input does nothing. `ParserApi::bump_keyword` fails with `AnyWord` in both cases. 16 converted `ExtensionContext::bump` for exactly this reason, so leaving `bump_keyword` is an inconsistency with its own rule ("no silent kinds"). It is the best finding in A's list and the top finding I did not make. Fix as A says, or record extensions as out of scope in the Answer.

**A2 PARTLY.** True that `at_end`, `at_symbol` and `peek_text` on `ExtensionContext` take `&self` and the budget lives only in `ParserApi::spend`, so an extension looping on `at_symbol` hangs. But the ticket's Touches, Done-when and Goal all speak of `ParserApi` and hooks; extensions are not named, and the Done-when is tested for hooks. So it is not a missed Done-when item, and "test gap" is the wrong kind: it is the doc overclaim my B1 covers ("the same guarantees for every hook, however carelessly"). Take A's second fix (a sentence saying the extension surface keeps no budget, and which ticket closes it). Adding a budget to `ExtensionContext` would change its `&self` read calls, which is a larger API change than 16 asks.

**A3 AGREE.** `operators_after(.., wraps: &mut usize)`, `array_brackets(.., wraps)`, `nested` and `wrap` are four ways to pair enter and leave, and `leave_nesting_by` saturates. I traced every caller and each is balanced today, as A also found. Same issue as my B8; I would keep it a nit, because A's suggestion (return the count) is only worth doing if depth accounting grows again (11 adds hook places).

**A4 AGREE.** No `size_of` test exists, and the reason for the box is recorded only in the 16 Answer and the `ParseError` doc comment. A's fix (a `size_of::<Result<(), ParseError>>()` test) is the right cheap guard; I add a stack-margin test (B4). The point that 15's Answer does not mention the box is also mine (B5).

**A5 AGREE.** `a_dialect_with_more_kinds_than_fit_fails_to_build` tests `SyntaxError::TooManyNodeKinds` in the parser. In authoring the variant appears only in `From<SyntaxError>`, `Display`, and the `display_parity` table, which hard-codes `65_446`. The Done-when says "fails `build()` with its error variant", and the user-facing type is `DialectError`. A mapping arm to the wrong variant would pass. I did not notice this. Severity right (test gap, small).

**A6 PARTLY.**

- Agree on the doc: 15's Answer says "Deviation: none" while changing the views' API (my B5).
- On `::`: I ran `a::int` 200,000 times and got `nesting_too_deep`, so A's claim is true. design.md "Chains and depth" does say `::` is not chained, and the ticket's rule names only `+`, `AND`, `||`. So it is documented, not hidden. Whether a long `::` chain should be flat is a ruling question, not a departure from the ticket's examples. The right action is to list it in the Answer as a choice with a reason and let the user rule. I would not call it a deviation from the ticket.

**A7 PARTLY.** True: the CLI and invariants runs have no 200,000-term `UNION` or `JOIN` input. I ran both (and `CROSS JOIN`, `CASE WHEN`, `IN` lists, `WITH` lists) by hand with the built binary and all exit 0 with no abort, so the code is right today. It is a regression guard for `parse_set_expression`'s `chain` logic, whose flat-chain claim is the new behaviour of 15. Cheap to add `UNION` and `UNION`/`INTERSECT` to `long_inputs()`; `JOIN` was never made flat by this ticket, so it is not a regression risk of 15. Low.

**A8 PARTLY.** Agree the path check is vacuous under Bazel (my B10) and that the id check is what protects the merge. Disagree with "drop it": on question 4 I would keep it. The ticket's Done-when "`snowflake_poc.jsonl` is gone" is a statement about the working tree, and under Cargo the check fails if the file comes back. Dropping it leaves nothing that tests the first half of that Done-when. A mention in a negative test does not break "nothing refers to it". If A's rename is wanted, rename only. We agree the dialect-name test stays.

**A9 AGREE.** All four are accurate: `AnyWord` prints "a word" for `bump_name` (my B9); the `HookMadeNoProgress` help is wrong for the budget (my B2, where I also note the Done-when names the variant, so splitting needs a ruling); the release-build fallback turning a word into an `Error` token with no parse error (my B3, where I propose the `bump` split that removes the assert and the fallback together; A's alternative of reporting an error is the weaker fix, since it adds a runtime path for a bug that a signature can make impossible). The `run.clear()` in `infix_operators` is redundant after the `take` in that branch but needed on the path where no operand has been seen, so it is harmless; a nit at most.

## The five open questions

1. **Roadmap.** We agree.
2. **Views API removal.** We agree: accept, record as a deviation in 15's Answer. A adds that the ticket's Touches should name `chronicle-views`; I agree.
3. **GLOSSARY "Chain".** We agree on leaving it out. A suggests a "Chain" line in the parser README's implementation terms, as I did.
4. **`snowflake_poc` mentions.** We disagree on the benchmark test only. A: trim the path check (A8). Me: keep it (it is the only test for the first Done-when item), noting it is vacuous under Bazel. Both keep `the_snowflake_poc_name_is_gone`. This is a nit either way.
5. **Boxing `ParseError`.** We agree: accept, pin with a test, record in both Answers. I add a stack-margin test as well as the `size_of` assertion.

## Effect on my own list

- Add A1 and A5 to my findings: both are real and I missed them. A1 is the strongest single finding in either review; I would rank it above my B3.
- Merge A2 into my B1, A3 into B8, A4 into B4, A6 (doc half) into B5.
- Nothing in A contradicts my B2 or B6; B6 (the Postgres ratchet guards one case) is single-reviewer.
