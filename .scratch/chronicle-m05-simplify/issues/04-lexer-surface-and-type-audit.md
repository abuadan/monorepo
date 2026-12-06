# M5-04 Lexer surface and type audit

Type: task
Status: open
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
