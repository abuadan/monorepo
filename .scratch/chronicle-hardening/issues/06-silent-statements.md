# Hardening-06 No statement is skipped silently

Type: task
Status: open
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
