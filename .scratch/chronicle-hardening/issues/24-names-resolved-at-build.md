# Hardening-24 Dialect mistakes fail when the dialect is built

Type: task
Status: open
Blocked by: chronicle-m20-base/03

## Goal

A dialect author's mistake is a `DialectError`, never an SQL error a user sees (R5, D73).

## Touches

- `run_operand_hook` (`grammar/hooks.rs`): a missing level reads as power 0. `hook_needs_call`: a missing slot gives an empty operator name
- `grammar/engine.rs` and `grammar/expr.rs`: an unknown private kind becomes `SyntaxKind::Error` or a generic kind, and an author's mistake is reported as an SQL error
- `binding` (`operators.rs`) saturates levels at `u8::MAX`

For all of them: resolve names to ids in `compile`, and fail there.

## Done when

Tests first (conventions.md).

- each mistake is a typed error at build, and the run-time fallback is gone
