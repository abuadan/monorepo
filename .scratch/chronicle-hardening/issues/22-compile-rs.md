# Hardening-22 `compile.rs` as one method per check

Type: task
Status: open
Blocked by: chronicle-m20-base/03

## Goal

Validating a dialect's syntax reads as a list of checks.

## Touches

- `compile` (254 lines) and `check_dispatch` (186 lines) in `chronicle-parser/src/syntax/compile.rs`, with helpers of up to 8 arguments. A `Compiler` struct with one method per check
- the check that a word or symbol is declared exists about five times. One function
- needless clones of words and levels in `compile`
- then remove `too_many_arguments = "allow"` from `rust/Cargo.toml`

## Done when

- every dialect-building error keeps its variant, message and order
