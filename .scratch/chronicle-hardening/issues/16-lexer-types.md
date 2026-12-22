# Hardening-16 Lexer types that cannot be wrong

Type: task
Status: open
Blocked by: none

## Goal

A lexical configuration is valid once built, and a defect sits on the token that has it (R5).

## Touches

- about 12 functions in `chronicle-lexer/src/scanner.rs` return `(RawKind, Option<LexErrorKind>)`, and `continuation_gap`, `one_string_extent` and `string_part_ranges` return `(value, bool)`. Put each defect on the variant that can have it
- `LexicalConfig` is public fields with a separate `check()`, and `Lexer::new` takes an unchecked one. It takes a validated type
- `StringPrefix::new` accepts combinations `check()` rejects. Reject them in `new`
- `ParameterStyles` is three bools, and `Token` mixes public and private fields. A set of an enum; private fields
- a private function in `scanner.rs` guesses from the character before it whether `[` opens a quoted name. The gap is in roadmap.md, "Known gaps"; no built-in dialect declares both meanings. Reject that configuration when the dialect is built, until the grammar can decide
- a surrogate pair in `U&` is an error everywhere, but Postgres accepts it. D91 states the error, so this needs a ruling (roadmap.md suggests a declared choice)

## Parts

1. Defects on tokens
2. A validated `LexicalConfig`
3. Surrogate pairs, once ruled

## Done when

Tests first (conventions.md); token snapshots unchanged.

## Docs

- `chronicle-lexer/LEXING.md`; roadmap.md known gaps; D91 if ruled
