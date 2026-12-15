# M20-02 `SyntaxHook` tracer with SQLite `PRAGMA`

Type: task
Status: resolved
Blocked by: chronicle-m20-base/01

## Goal

Replace string-linked rules with typed Rust hooks against a public parser API (D73; design.md, dialect model). Prove the API end to end on one construct before porting everything (03).

## Slice

SQLite `PRAGMA` parses through `impl SyntaxHook for PragmaStatement`; its node kind comes from `p.node::<PragmaStatement>()`, with no name strings.

## Touches

- `chronicle-parser`: a public `ParserApi` with only what `PragmaStatement` needs (peek and consume, wrapping, `Expectation` errors)
- `chronicle-dialect`: `SyntaxHook` (`first_words`, `parse(&self, p: &mut ParserApi)`) and the builder's `.statement(..)`
- `chronicle-dialects/src/sqlite.rs`

## Notes

- Shape the hook trait so lowering can be added on the same type (`LowerHook`, 07) without breaking it: one hook per construct holds its parsing and its lowering (D21).
- The kind is allocated for the hook's type when the dialect is built; dialect kinds are `u16` from `SyntaxKind::CORE_END`, and their numbers need not be stable across versions.
- Today `chronicle_parser::added_constructs(&Dialect)` finds dialect nodes by kind and misses a construct that reuses a core kind; typed hooks with their own kinds remove that limit. Each hook's entry is listed there.

## Done when

Tests first (conventions.md).

- `PRAGMA foo = 1` parses to the same CST shape as today
- the engine's guarantees hold for hooks and are tested: a hook that accepted its first words consumes at least one token, events balance, errors carry exact spans, recovery synchronises on the hook's first words
- expectations use `Expectation`, not prose

## Out of scope

- porting the remaining rules (03); lowering (07)

## Docs

- design.md dialect model, if the API differs from it

## Answer

Resolved 14 December 2026. SQLite `PRAGMA` parses through `impl SyntaxHook for PragmaStatement`, with its kind from `p.node::<PragmaStatement>()`; the old `PRAGMA` rule and its `ParserExtension` are deleted. Engine guarantees are tested with test hooks in `chronicle-parser/src/hook_tests.rs` (progress, balanced events, exact spans, recovery, a failed `wrap` closing its node); build checks in `chronicle-dialect/src/hook_tests.rs` (undeclared words, duplicate hooks, ambiguity with forms, hooks and query starts). Errors are `Expectation` values (`Number` and `LiteralOrWord` added); a hook that consumes nothing is `HookMadeNoProgress`. Behaviour change: a sign in a pragma value must be followed by a number, and reserved words other than `ON`, `DELETE` and `DEFAULT` are rejected as values.

The placement (the hook API in `chronicle-dialect`, over a public `HookEngine`, `hook::run` and `ErrorId`) is superseded by D90 and moved by 10; the tests carry over.
