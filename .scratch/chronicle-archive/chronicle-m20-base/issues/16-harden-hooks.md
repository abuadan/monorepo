# M20-16 Harden the hook API: end of input, no hangs, no silent kinds, nesting depth

Type: task
Status: resolved
Blocked by: none (10 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`)

## Goal

Every guarantee design.md claims for hooks holds against a hook written carelessly (D90; design.md, "The parser engine"). Found by the review panel on 14 December 2026:

- **A hook can hang the parser.** `bump` does nothing at end of input (`ParserApi::bump` in `chronicle-parser/src/hook.rs`, which forwards to `Parser::bump` in `chronicle-parser/src/parser.rs`), and `ParserApi` has no `at_end` and `Terminal` no end-of-input variant, so an ordinary "skip to `)`" loop spins forever. Progress is checked only after the hook returns, so hook.rs's "a broken hook cannot stall the parse" overclaims.
- **`node::<H>()` silently returns `SyntaxKind::Error`** for a type that is not registered (`ParserApi::node` in `hook.rs`).
- **Hooks skip nesting accounting**, so once 11 adds recursive places (`p.expr()` inside an expression hook) a hook can recurse past `MAX_DEPTH` and overflow the stack.
- **Kind numbering saturates** instead of failing the build when kinds run out.
- **A word's kind is guessed** (D91). `Input::syntax_kind` gives a word `Keyword` or `Identifier` from the dialect's reserved list, plain `bump()` keeps that guess (44 calls outside tests), and the grammar overrides it only where it calls `bump_name` or `bump_keyword`. `FoundToken::describe` reports the guess.

## Slice

A test hook whose loop is `while !p.at(")") { p.bump()?; }` on unclosed input ends with an `Expectation` error at the end of input, instead of hanging.

## Touches

- `ParserApi`: `at_end()`; `bump` at end of input fails with a `Reported` (an `Expectation` at the zero-width end span, R8), so the `?` ends the loop; `bump` and the other consuming calls become `#[must_use]` results where they can fail
- a no-progress budget: after a bounded number of `ParserApi` calls at the same position, every call fails with `HookMadeNoProgress`, so a loop that never consumes ends too
- `node::<H>()` for an unregistered type: an error the build or the call reports, never a silent `Error` kind (prefer making it impossible: the hook's own kind is passed in, `p.node_self()`, and other hooks' kinds are reached only through registered types)
- `wrap` counts nesting depth against `MAX_DEPTH`, with the same typed error as the core grammar
- kind allocation fails the build with a typed `DialectError` when kinds run out (R4)
- **no guessed word kinds** (D91):
  - `Input::syntax_kind` loses its word arm; the input answers language facts only (`is_reserved_as_name`, `keyword_class`);
  - every word is consumed with `bump_keyword()` or `bump_name()`;
  - `bump()` on a word fails the way the other hook misuse above fails, never with a silent kind;
  - convert the plain `bump()` calls that consume words;
  - `FoundToken::describe` reads the dialect's word data directly

## Notes

- Blocked by 10 so the code is changed once, after the hook API has moved into the parser.

## Done when

Tests first (conventions.md).

- the slice's hook ends with an error at the end of input; a hook that loops calling `at` without consuming ends with `HookMadeNoProgress`; both within a time bound in the test
- `node::<Other>()` for an unregistered `Other` is an error, tested by kind
- a self-recursive test hook on deeply nested input gives the nesting error, not an overflow
- a dialect with more hook kinds than fit fails `build()` with its error variant
- `bump()` on a word is an error, tested by kind, and no word reaches the tree without the grammar choosing `Keyword` or `Identifier`; tree snapshots change only where the old guess was wrong, each listed in the Answer
- design.md's guarantees paragraph claims only what these tests show

## Out of scope

- new places for hooks (11)

## Docs

- design.md "The parser engine" (the guarantees); `hook.rs` module docs
- `chronicle-lexer/LEXING.md` "Where the code is today" (remove the keyword-or-name line); `chronicle-parser/README.md` (the pipeline line: `Input` no longer classifies words)

## Comments

- 18 December 2026: D91 now says only the grammar decides a word's tree kind. The "no guessed word kinds" work is added here, because it belongs with "no silent kinds".

## Answer

Built test first: every Done-when behaviour below was a failing test before the code (red runs: the new API failing to compile; the SQLite snapshot showing `Identifier` for `GLOB`; and temporary mutations, each reverted: `wrap` without nesting overflows the stack and aborts, `bump` at the end of input that succeeds without consuming, and an unlimited budget, both time out, and kind allocation without the check builds).

- **End of input and no hangs.** Every `ParserApi` call that reads or consumes input returns a `Result`, so a misused parser ends the hook through its `?`. `ParserApi::at_end` is new. `ParserApi::bump` at the end of input fails as `UnexpectedEof` expecting the new `Expectation::AnyToken`, at the zero-width span after the last significant token (R8). A no-progress budget (`NO_PROGRESS_BUDGET`, 1024 calls at one position, in `hook.rs`) makes every call fail with `HookMadeNoProgress` once used up; the error points at the next token, or zero-width at the end of input. `HookMadeNoProgress` has a typed `cause`, `NoProgress::ConsumedNothing` (the hook returned having consumed nothing) or `NoProgress::LoopedInPlace` (the budget ran out), each with its own message, label and help; the code and the first cause's wording are unchanged. Tests (`hook_tests.rs`): `a_hook_skipping_to_a_closer_that_never_comes_ends_at_the_end_of_input` (the slice), `a_hook_that_peeks_without_consuming_ends_with_no_progress` and its end-of-input twin, each run on a thread with the default stack and a 20-second bound.
- **No silent kinds.** `ParserApi::node_self` gives the hook's own kind (`ParserApi` is now built with the running hook's slot). `ParserApi::node::<H>()` returns a `Result` and fails with the new `ParseErrorKind::HookNodeNotRegistered { hook, node }`. Test: `the_node_of_a_hook_type_the_dialect_does_not_register_is_an_error`.
- **Nesting.** `ParserApi::wrap` counts one level through `Parser::enter_nesting` and `Parser::leave_nesting`, the same pair `Parser::nested` now uses, so hooks and the core grammar fail with one `NestingTooDeep` built in one place. Test: `a_self_recursive_hook_on_deeply_nested_input_gives_the_nesting_error` (100,000 levels, error at the 257th `DEEP`).
- **Kind numbering.** `allocate_hook_kinds` in `syntax/compile.rs` fails with the new `SyntaxError::TooManyNodeKinds { max }` (flattened into `DialectError::TooManyNodeKinds`) when private kinds plus hook kinds need more than the 65,446 numbers above `SyntaxKind::CORE_END`; nothing saturates. Tests: `a_dialect_with_more_kinds_than_fit_fails_to_build` in `syntax/hook_tests.rs`, which also shows a dialect filling every number exactly still builds, and, through authoring's `build()`, `a_dialect_with_more_node_kinds_than_fit_fails_to_build` in `chronicle-authoring/src/dialect.rs` (`DialectError::TooManyNodeKinds`). To keep that test fast, `register_node` now finds duplicate private node names with a set (`PrivateNodes`) instead of scanning a list.
- **No guessed word kinds (D91).** `Input::syntax_kind` is replaced by `Input::tree_kind`, which returns `TreeKind::Fixed(kind)` for punctuation, literals, trivia and error tokens, and `TreeKind::Word` for a clean word. `Parser::bump` takes no word: a word there is a grammar bug, stopped by a `debug_assert` (in release the token is kept as an `Error` token, never a guess). The core grammar's word-consuming `bump` calls now say what they consume: `bump_keyword` for `AS`, `DISTINCT`/`ALL`, `RECURSIVE` and `expect_keyword`, and `Parser::bump_operator_part` for operator forms and three-operand separators (a word in an operator is a keyword of the operator). Recovery consumes the words it skips through `Parser::bump_skipped`, which chooses keyword for a reserved word and name otherwise, inside its `Error` node. `ParserApi` gains `bump_keyword` and `bump_name`; `ParserApi::bump` on a word fails with the new `ParseErrorKind::WordWithoutKind { construct }`, and so does `ExtensionContext::bump`, which now returns a `Result` and also fails at the end of input. `ExtensionContext::bump_keyword` returns a `Result` too and fails expecting `Expectation::AnyWord` at a non-word and at the end of input, as `ParserApi::bump_keyword` does. `FoundToken::describe` reads the dialect's word data (`Input::is_keyword`). Tests: `bump_on_a_word_is_an_error_that_names_the_hook`, `a_hook_chooses_whether_a_word_is_a_keyword_or_a_name`, `bump_name_at_a_non_word_expects_a_word_or_a_quoted_name`, `an_extension_that_bumps_a_word_fails_and_names_itself`, `an_extension_that_bumps_at_the_end_of_input_fails`, `an_extension_that_bumps_a_keyword_at_a_non_word_fails`, `an_extension_that_bumps_a_keyword_at_the_end_of_input_fails`. That no word reaches the tree without the grammar choosing is enforced by the `debug_assert` in `Parser::bump` across the whole test suite: before `AS` was converted, 11 parser tests stopped on it. design.md and `chronicle-lexer/LEXING.md` "Where the code is today" say so; M20-12 makes it impossible by type.
- **Snapshots.** No existing snapshot changed. The old guess was wrong only for operator words a dialect declares but does not reserve; among the built-in dialects that is SQLite's `GLOB`, `REGEXP` and `MATCH` (and their `NOT` forms), which were `Identifier` and are now `Keyword`. New test: `an_unreserved_operator_word_is_a_keyword_of_the_operator` in `chronicle-dialects/src/sqlite.rs`. Every ANSI operator word is a reserved `Keyword`, so no other tree changes.
- **Docs.** design.md "The parser engine" (the guarantees, each with how it is kept, and `p.node_self()`). They claim only what the tests show: the guarantees hold at a hook's calls to its `ParserApi` (a loop that never calls the parser, or calls only `node`, `node_self` or `expected`, is not stopped), nesting is bounded through `wrap` and the core grammar's entry points (recursion through `p.expr()` is M20-11's to close), and `ParserExtension` keeps no progress budget until M20-03 deletes it. The same in the `hook.rs` module docs. `chronicle-lexer/LEXING.md` "Where the code is today" (the keyword-or-name line replaced by the `debug_assert` departure, fixed in M20-12); `chronicle-parser/README.md` (the pipeline line and the Input term). roadmap.md: the M20-16 known-gaps row is removed.

Deviations, with reasons:

- `ParseError` now boxes its details (`ParseError(Box<Details>)`, fields private as before, so no caller changes), and `Reported` holds the `ParseError` directly. A compile-time check beside the type keeps `Result<(), ParseError>` one pointer wide. Reason: Bazel builds tests unoptimised, where every `Result<_, ParseError>` temporary takes its own stack slot. At 120 bytes per error, one nesting level of a prefix chain took about 8.8 KB, so a 2 MiB test stack held only about 250 levels at `opt-level = 0`, below `MAX_DEPTH` (256), even at the base commit. This change's slightly larger frames pushed `the_nesting_error_has_its_own_code_and_help` (300 `NOT`s) over the edge under Bazel. With the box, 256 levels fit. This is M20-15's concern (no input aborts the process), done here because 16 could not go green without it.
- Outside the ticket's list: `ExtensionContext::bump` and `ExtensionContext::bump_keyword` changed too (above), since they were other paths for a word, or any token, to reach the tree as a kind the grammar did not choose. Three new `Expectation` variants: `AnyToken` for a hook's `bump` at the end of input, `AnyWord` for `bump_keyword` at a non-word, and `AnyName` ("a word or a quoted name") for `bump_name`.
- `HookMadeNoProgress` gained a `cause` field (above) instead of a second variant, so the Done-when's name holds for both cases; the old cause keeps its code and wording (pinned by `a_hook_that_consumed_nothing_keeps_its_code_and_wording` and `a_hook_that_consumed_nothing_keeps_its_label`; the new one by `a_hook_that_looped_in_place_says_so_with_the_same_code`).

After the review panel (`.scratch/chronicle-reviews/2026-12-22-docs/m20-16-15-08-panel/judge.md`), fixed test first: J1 (the guarantees text, above); J3, `ExtensionContext::bump_keyword` (red: with the old body under the new signature, both new extension tests failed, no error reported); J4, the size check (red: unboxing `ParseError` fails to compile on it); J6, the `cause` (red: the new tests failed to compile without `NoProgress`); J8, `Parser::leave_nesting_by` subtracts under a `debug_assert` instead of saturating; J9, the authoring test (red: with authoring's mapping of `TooManyNodeKinds` changed to `max - 1`, it failed); J10, `AnyName` (red: did not compile without the variant); J12, `ParserApi::expected` and `Reported` say the error is built and held, not recorded.

Counts when 16 went green: `cargo fmt --check` clean; `cargo test --locked` 607 passed, 0 failed, in 43 test binaries (596 before; 11 new); `cargo clippy --locked --all-targets -- -D warnings` clean; `cargo doc --locked --no-deps` clean; `bazel test //rust/crates/...` 31 of 31 pass.

Counts after the review fixes, with 16, 15 and 08 together: `cargo fmt --check` clean; `cargo test --locked` 629 passed, 0 failed, in 43 test binaries (621 before the fixes; 8 new: 5 from 16, 2 from 15, and the authoring kind test, which is 16's); `cargo clippy --locked --all-targets -- -D warnings` clean; `cargo doc --locked --no-deps` clean; `bazel test //rust/crates/...` 31 of 31 pass.
