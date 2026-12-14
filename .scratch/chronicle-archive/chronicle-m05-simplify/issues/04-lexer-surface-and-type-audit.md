# M5-04 Lexer surface and type audit

Type: task
Status: resolved
Blocked by: chronicle-m05-simplify/02

## Goal

The scanner/lexer/input split is drawn in three places across two crates, and several types on the source-to-view path exist for no reason. Make the pipeline legible before the owned AST adds another layer.

## Slice

`LEXING.md` shows one pipeline: `Scanner` (extents) → `Lexer` (token kinds) → parser `Input` (dialect classification) → grammar.

## Touches

- `chronicle-lexer`
- `chronicle-parser`
- `chronicle-dialect` re-exports

## Done when

Tests first (conventions.md).

- `Scanner` is private to `chronicle-lexer`
- a written list of every type on source → token → event → tree → view and dialect builder → compiled config, each with its reason; those without one deleted (candidates: `Name` vs `NodeName`, `Symbol` re-exports)
- all tests pass

## Out of scope

- dialect hook API (M6)

## Docs

- chronicle-lexer/LEXING.md
- design.md design questions: mark answered

## Comments

`Scanner` is now a private struct in `chronicle-lexer`, and `RawToken` and `RawKind` are crate-private. Their only users were the lexer's own tests; the `chronicle` facade stopped re-exporting `RawKind` and `RawToken`. `Scanner::new` was deleted (only tests called it), and the tests use `Scanner::with_config`. `Lexer` is the one way in.

The type audit is the table in design.md ("Type audit"), covering source to view and builder to compiled config. One deletion came out of it: `TokenClassification`, an enum holding the same pair as `Token::kind()` and `Token::error()`. `Token` now holds `kind` and `error` directly (fields private, built with `Token::new` or `Token::reclassified`), and `input.rs` uses those instead of struct literals. `Name` versus `NodeName` and the `Symbol` re-export through `operator_form` were kept: both belong to the string-linked dialect hooks that M6 replaces, so changing them now would be redone. Reasons are in the list.

`LEXING.md` has one diagram: `Scanner` (extents) → `Lexer` (token kinds) → `Input` (dialect classification) → grammar. design.md marks the Lexing and "similar structures" questions answered; roadmap M5 steps 4 and 5 are done and the table row says M5-01 to M5-04.

Tests first: the lexer test that matched on `token.classification` no longer compiles once the type is gone, and its assertions on `kind()` and `error()` stay. No new error types; `LexError`, `LexErrorKind` and `SourceTooLarge` are unchanged.

What ran: `cargo test --locked` (12 Chronicle crates), `cargo clippy --locked --all-targets -- -D warnings`, `cargo doc --locked --no-deps`, `bazel test //rust/crates/...`: all pass (269 Cargo tests; 18 of 18 Bazel targets).
