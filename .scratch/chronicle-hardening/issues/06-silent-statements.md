# Hardening-06 No statement is skipped silently

Type: task
Status: resolved
Blocked by: none

## Goal

A statement Chronicle cannot lower is counted, with its reason (R15, D10).

## Touches

- `lower` (`chronicle-ast/src/lower.rs`): a statement that parses but cannot be lowered becomes `Statement::Error`, which `bind` (`chronicle-binder/src/bind.rs`) ignores. No corpus case does this (checked), but the path is open. It becomes `NotChecked` with a reason, and `Error` keeps to syntax errors (D78)
- `lower` returns an empty list if the root has the wrong kind. Make that unrepresentable, or a typed error
- lowering returns `Option` for "unexpected shape", so the reason is lost and becomes `Other`. `Result<T, UnexpectedShape>`, naming the node and what was expected

## Done when

Tests first (conventions.md).

- a hand-built tree of an unexpected shape lowers to a counted `NotChecked` with its reason, and the binder reports it
- lowering a statement that parsed never gives `Statement::Error`, over every corpus and fixture

## Out of scope

- statements that get a node of their own (`chronicle-m20-base/17`). That ticket edits the same functions: say so before starting if it is in progress

## Docs

- design.md ("Lowering never decides what is analysed")

## Answer

Built on 23 December 2026.

**The bug was real, through a dialect's hook only.** A statement hook may open any core node. One that opened a node that is no statement (a `SetClause`), or an `Error` node, parsed without an error, lowered to `Statement::Error`, and the binder said nothing. No built-in dialect does this.

**`Statement::Error`** now stands for a syntax error and nothing else (D78). In a parse without errors there is none; in one with errors, a node under the root that is no statement and holds no error is `NotChecked` too.

**The reason.** `NotCheckedReason::UnexpectedShape` holds the innermost node whose shape is not known and what lowering looked for in it (`ExpectedPart`). Every step of lowering that could give up with `None` returns `Result<T, UnexpectedShape>`. `NotCheckedReason::Other` and `StatementKind::CreateTable` are deleted, because nothing makes them any more. A statement kept whole for its shape, such as `MERGE INTO (SELECT 1) x`, gives this reason instead of `StatementKind(Merge)` or `View`.

**The wrong root.** `lower` no longer casts the root, so there is no wrong kind to handle: it reads the children of whatever root the `Parse` has.

**Found on the way, fixed.** A word directly in a `SelectList` or a `FromClause` that is no comma was dropped (R15). It is kept in the `SELECT`'s `not_checked`. Again only a hook can build one.

**Tests.** `chronicle/tests/ast/shapes.rs` builds the trees with hooks and checks what lowering keeps and what the binder reports. `every_corpus_case_lowers` (now over Snowflake's own cases too) and `chronicle/tests/lowering.rs` check that nothing that parses lowers to `Statement::Error`.

**Not measured.** Lowering speed. Parsing is not touched.
