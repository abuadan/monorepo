# Hardening-13 Source ids, offsets and decimal types

Type: task
Status: open
Blocked by: none

## Goal

The lowest crates admit no invalid value (R5).

## Touches

- `to_u32` (`chronicle-source/src/lib.rs`) saturates offsets at `u32::MAX`. A typed error
- `FileId(pub u32)` can be forged. A private field, made only by `SourceMap`
- `LineIndex::line_col` hides an out-of-range line with `unwrap_or_default()`. Return an `Option`
- `chronicle-diagnostics` and `chronicle-source` depend on the lexer only for text types. Move those types down; the crate map (D27) changes first
- `chronicle-types`: a scale without a precision is allowed and `Display` drops it, and `with_time_zone` is a bool. Nested enums, kept small, since M23 replaces the closed `DataType` (D4)

## Done when

Tests first (conventions.md).

## Out of scope

- the source set (`chronicle-m20-base/05`). It changes the same crate: say so before starting if it is in progress

## Docs

- design.md crate map and dependency diagram
