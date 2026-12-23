# Hardening-13 Source ids, offsets and decimal types

Type: task
Status: resolved
Blocked by: none

## Goal

The lowest crates admit no invalid value (R5).

## Touches

- `to_u32` (`chronicle-source/src/lib.rs`) saturates offsets at `u32::MAX`. A typed error
- `FileId(pub u32)` can be forged. A private field, made only by `SourceMap`
- `LineIndex::line_col` hides an out-of-range line with `unwrap_or_default()`. Return an `Option`
- `chronicle-diagnostics` and `chronicle-source` depend on the lexer only for text types. Move those types down; the crate map (D27) changes first
- `chronicle-types`: a scale without a precision is allowed and `Display` drops it, and `with_time_zone` is a bool. Nested enums, kept small, since M23 replaces the closed `DataType` (D4)

## Parts

1. Text types, offsets and lines (`chronicle-source`, `chronicle-lexer`, `chronicle-diagnostics`)
2. `FileId`
3. Decimal and timestamp types, after part 2 of M20-28, which changes the same files

## Done when

Tests first (conventions.md).

## Out of scope

- the source set (`chronicle-m20-base/05`). It changes the same crate: say so before starting if it is in progress

## Docs

- design.md crate map and dependency diagram

## Answer

Built on 23 December 2026.

**Part 1, text types, offsets and lines.**

- **No new crate.** The crate map already gave `SourceText` to `chronicle-source`; the code had it in the lexer. It moved there with `SourceTooLarge`, `TextRange` and `TextSize`, and the dependency turned round: the lexer depends on source, and `chronicle-diagnostics` no longer depends on the lexer. The lexer re-exports the four, because its own signatures use them.
- **Offsets do not saturate.** `LineIndex::new` adds up `TextSize`s and converts nothing. The other conversions start from a `SourceText`, whose size is proven, so there is no new error: `SourceMap::produce` turns places into offsets only once the whole text is known to fit, and one that does not is `SourceTooLarge`, as before. `SourceFile` holds the proven text and gives it as `source_text`.
- **`on_characters`** is a method of `SourceText`, no longer a function of any `&str`.
- **`LineIndex::line_col`** returns `None` past the end of the text, where it used to give the end. So does `SourceMap::line_col`. The renderer shows wrong spans at the end on purpose, and asks for that by name: `nearest_line_col`. Rendered output is unchanged.

**Speed**, before and after, three alternating rounds over the benchmark's 34 cases: lexing and parsing both 0.2% faster, which is noise.

**Part 2, `FileId`.** Its field is private, so only `SourceMap` makes one; a doc test that must not compile holds that. Nothing but tests made their own ids. They now take one from a map. An id still means nothing to another map, which may give the same number to a file of its own: the type does not record its map, and its documentation says so. Speed cannot have changed: the benchmark program's machine code is identical before and after.

**Part 3, decimal and timestamp types** (`chronicle-types`).

- **`DataType::Decimal(Option<DecimalSize>)`**: a `DecimalSize` always has a precision and may have a scale, so a scale cannot stand without one. Before, such a value printed as `decimal`, without its scale. `NUMERIC(10)` and `NUMERIC(10, 0)` stay different: the type says what is written.
- **`DataType::Timestamp { time_zone: TimeZone }`**, `With` or `Without`, in place of a bool.
- **`sizes`** (`chronicle-views/src/data_type.rs`) returns the sizes that are written, at most as many as the type takes, and no longer an array with empty places. Its errors are unchanged.
- No command prints a logical type, and what SQL means is the same as before.
