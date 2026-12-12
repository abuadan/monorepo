# M6-03 SyntaxHook tracer with SQLite PRAGMA

Type: task
Status: open
Blocked by: chronicle-m06-dialects/01, chronicle-m05-simplify/03

## Goal

Replace string-linked rules with typed Rust hooks against a public parser API (design.md, dialect model). Prove the API end to end on one construct before porting everything.

## Slice

SQLite `PRAGMA` parses through `impl SyntaxHook for PragmaStatement`; its node kind comes from `p.node::<PragmaStatement>()`, no name strings.

## Touches

- `chronicle-parser` public `ParserApi`
- `chronicle-dialect` builder `.statement(..)`
- `chronicle-dialects/src/sqlite.rs`

## Notes

- Hook trait shape and `p.node::<T>()` kind allocation are in design.md, dialect model (`SyntaxHook::first_words` and `parse(&self, p: &mut ParserApi)`; the kind is allocated for the hook type when the dialect is built; dialect kinds are `u16` from `SyntaxKind::CORE_END` (M5-03) and numbers need not be stable across versions: decisions.md, 5 December). The `ParserApi` method set (peek/consume, wrapping, `Expectation` errors) is shaped by this tracer; add only what `PragmaStatement` needs.

## Done when

Tests first (conventions.md).

- a test parses `PRAGMA foo = 1` to the same CST shape as today
- engine guarantees hold for hooks and are tested: a hook that accepted its first words consumes at least one token, events balance, recovery synchronises on the hook's first words
- expectations use `Expectation`, not prose

## Out of scope

- porting all remaining rules (04)

## Docs

- design.md dialect model: status
