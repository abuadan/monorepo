# M20-02 `SyntaxHook` tracer with SQLite `PRAGMA`

Type: task
Status: open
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
