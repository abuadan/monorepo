# Hardening-02 Suggested fixes that are wrong

Type: task
Status: resolved
Blocked by: none

## Goal

A fix is right, or says it might not be; one mistake is one error (D85, R8).

## Touches

- `suggestions` (`chronicle-parser/src/error/diagnose.rs`) takes the closing quote from the token's first character. Reproduced: `E'abc` suggests closing with `E`, `U&'abc` with `U`. Take it from the token's shape (D91, "A token carries its shape")
- `insert_closer` (same file) is always `MachineApplicable`. Reproduced: it writes `VARCHAR()TRUE))` and `f(*), 1)`. `MaybeIncorrect`, unless the fixed text parses
- reproduced: `VARCHAR(TRUE)` gives "expected a size" and "expected `)`" at one token. The second error at the same position is suppressed
- reproduced: an unterminated dollar string or quoted identifier has no fix. Suggest the real closer
- reproduced: an unterminated string carries the note about what a `SELECT` list is (`select_item` in `chronicle-dialects/src/ansi/query.rs`). A lexical error gets no construct note

## Done when

Tests first (conventions.md), by kind and span (R11).

- each case above is a test with the exact edit and applicability
- over every built-in dialect's broken fixtures, applying each `MachineApplicable` fix gives text without that error

## Out of scope

- the generated version of the last check (10)

## Answer

All five findings were real and are fixed, each with a failing test first.

- **The closing quote.** The lexer gives an unterminated quote a shape, `Shape::Unterminated(MissingCloser)`, and the parser takes the closer from it (`Help::CloseQuote`), never from the token's text (D91). `E'abc` and `U&'abc` are closed with `'`; a string ending in a backslash that escapes gets no fix, because the backslash would escape the closer too.
- **`insert_closer`** is always `MaybeIncorrect`. `ParseError::to_diagnostic` has the source and no dialect, so it cannot show that the fixed text parses.
- **One mistake, one error.** The error for a missing `)` is left out at the token that already failed, if that bracket is closed later in the same statement (`Input::is_never_closed`, computed once and only for a parse that fails). A bracket nothing closes is still reported beside the mistake in it. A lexical error is no longer repeated once per bracket around it.
- **Dollar strings and quoted names** are closed with their own closer; the part of a dollar delimiter already written is not repeated.
- **Notes.** `ParseError::with_help` adds nothing to a lexical error, so no construct's note reaches one.

**Harness.** `check_invariants` requires a `MachineApplicable` fix to remove its error and add none, over every fixture case; six broken cases were added to each dialect. The parser offers no `MachineApplicable` fix now, so this guards later ones.

**Red run.** 8 of the 15 tests in `diagnostics.rs`, all four conformance fixtures and the changed counts in `recovery.rs` failed against the old code. For example, `SELECT E'abc` was closed with `E`, and `VARCHAR(TRUE)` gave two errors at `26..30`. The lexer's own test of the new shape has no red run, because it needs the new type to compile.

**Compared with the old parser** over every corpus and fixture statement and broken variants of each, in four dialects: of 91,418 failing parses, 89,001 are identical, 1,925 lost only a second "expected `)`", 163 lost only a repeated lexical error, and 329 kept the error but lost its pointer to the opener. Every position that had an error still has one.

**Expectations changed.** Four counts in `a_mistake_in_brackets_does_not_resume_at_the_commas_and_joins_inside_them` go from 2 errors to 1; `an_unclosed_parenthesis_points_at_both_places` reads the first suggestion, not the first machine-applicable one; `'open` has the new shape in `shapes.rs` and in the lexer's test. No snapshot or accepted-list changed.

**Left open.** A missing `)` is inserted after the last text that is not blank, which can be inside a comment: `SELECT f(1 -- c`, a new line and `FROM t` suggests `f(1 -- c)`. It was so before, and is now marked as a guess.

**Checks** on the hardening branch, every crate: `cargo test --locked` 764 passed (754 before), clippy, docs and formatting clean, `bazel test //rust/crates/...` 40 of 40 pass. A first Bazel run on an overloaded machine hit the time limit in `chronicle_parser_test` and `chronicle_cli_lib_test`; the two tests use the same processor time with the old and new parser.
