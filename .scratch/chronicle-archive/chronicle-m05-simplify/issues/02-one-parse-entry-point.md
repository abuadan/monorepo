# M5-02 One parse entry point, no TreeSink

Type: task
Status: resolved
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

## Answer

Resolved 12 December 2026.

What changed:

- `chronicle-parser`: `parse(source, &dialect) -> Parse` is the one entry point. It is the old `parse_with_recovery` renamed, so recovery behaviour is unchanged (always a tree plus `errors()`); callers that want a `Result` call `.into_result()`. `parse_events`, `parse_events_with_recovery` and `parse_with_recovery` are removed from the public API (the grammar function `grammar::parse_with_recovery` stays crate-private and the tests that inspect events call it directly).
- `TreeSink` and `RowanSink` are deleted. `sink.rs` became `tree.rs`: `build_tree(events, &input) -> GreenNode` is crate-private and `Parse` stores the `GreenNode` directly. `Event` and `Input` are crate-private. Module docs in `lib.rs` and `tree.rs` say why events exist (trivia is placed by one rule in one place).
- Public parser API: `parse`, `Parse`, the error types, `Code`/`Diagnostic` and the dialect re-exports. The `chronicle` facade drops `Event`, `Input`, `RowanSink`, `TreeSink`, `build_tree`, `parse_events*` and `parse_with_recovery`.
- Call sites only: `chronicle` CLI, `invariants.rs`, `chronicle-ast`, `chronicle-benchmark` (lib, bin, bench), `chronicle-dialect-testing`, `chronicle-sqlite` doc, and parser tests.
- Docs: parser README (API and glossary), roadmap M5 steps 1, 2 and the parser part of 7, design.md answers.

Tests first: three `compile_fail,E0432` doctests in the `chronicle` facade (importing `parse_events`, `parse_with_recovery`, `RowanSink`/`TreeSink`) failed while those were public (plus the updated `parse(..).into_result()` doctest failed to compile), and pass now. No `trybuild` needed; the facade already has a `rust_doc_test` target, so Bazel covers them.

What ran:

- `cargo test --locked` (12 crates): 271 passed, 0 failed, in 29 binaries (baseline 268 in 28; the +3 are the compile_fail doctests, which add one doctest binary run).
- `cargo clippy --locked --all-targets ... -- -D warnings`: clean.
- `bazel test //rust/crates/...`: 18 of 18 targets pass (no BUILD changes needed; the source glob picked up `tree.rs`).
- `bazel run //bazel/tools/format`: only Chronicle files touched.
