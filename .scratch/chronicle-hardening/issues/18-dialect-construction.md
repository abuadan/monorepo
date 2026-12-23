# Hardening-18 Built-in dialects are valid without `unreachable!`

Type: task
Status: open
Blocked by: chronicle-hardening/17

## Goal

A mistake in a built-in dialect fails at compile time, or in one reasoned place (R4).

## Touches

- `unwrap_or_else(|e| unreachable!(..))` avoids the lint in `dialect` (`acme-dialect`), each `build` in `chronicle-dialects`, `text_range` (`chronicle-lexer/src/lib.rs`, `chronicle-parser/src/unicode.rs`), and `len_u32` and `to_usize` (`shape.rs`). Compile-time checks, or one reasoned `expect`
- `#[allow(expect_used)]` on four `lexical()` functions. `symbol!` and `string_prefix!` checked at compile time, with the missing `Symbol` variants
- `HookSlot` compares with `Arc::ptr_eq`, so two dialects built the same way are unequal (`impl PartialEq for Syntax`). Compare by hook type, or drop `PartialEq`

## Done when

- a misspelt symbol in a built-in dialect does not compile
- no `unreachable!` hides a `Result` in library code

## Out of scope

- SQLite inheriting all of ANSI (`chronicle-archive/chronicle-m20-base/issues/28-sqlite-stands-alone.md`)
- the facts marked unverified in `snowflake.rs`: already in `.scratch/chronicle-later/spec.md`, which needs a Snowflake account because the documentation did not settle them
