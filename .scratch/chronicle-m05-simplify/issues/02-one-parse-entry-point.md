# M5-02 One parse entry point, no TreeSink

Type: task
Status: open
Blocked by: chronicle-m05-simplify/01

## Goal

Callers face four parse entry points and a `TreeSink` trait with one implementation. Collapse to `parse(source, &dialect) -> Parse` so every later layer (lowering, project analysis, LSP) is written against one call.

## Slice

Library users call `parse(..)` and `.into_result()`; nothing else is public.

## Touches

- `chronicle-parser`
- `chronicle` facade
- call sites in tests and the CLI

## Done when

Tests first (conventions.md).

- a test fails to compile against `parse_events*` from outside the crate (or is removed) and the public API is `parse`, `Parse`, error types, dialect re-exports
- `build_tree` returns a `GreenNode`; `TreeSink` and `RowanSink` deleted (R14)
- events kept; module docs say why they exist (trivia placed by one rule)
- all existing tests pass with only call-site changes

## Out of scope

- kind numbering (03)
- lexer surface (04)

## Docs

- chronicle-parser/README.md: glossary and public API
- roadmap.md M5
