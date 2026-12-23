# Hardening-16 Lexer types that cannot be wrong

Type: task
Status: in progress (part 1 of 3 done)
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

## Answer (part 1; parts 2 and 3 are open)

Built on 23 December 2026.

**Part 1, defects on tokens.** The finding was real in shape, not in behaviour: eleven functions returned a kind and an optional error, and only two of them could ever give one.

- `RawKind::BlockComment` holds a `CommentEnd` (closed or unterminated), and `RawKind::Unknown` means an unexpected character by itself. `RawToken` has no error field any more; `Lexer::next_token` reads the error from the kind.
- `continuation_gap`, `one_string_extent` (now `closed_part_len`) and `string_part_ranges` (now `closed_string_parts`) return an `Option`. What the `false` came with was never used.
- Unterminated strings and quoted names, and malformed numbers and words, are found when the token is classified (`classify_candidate`), not in `scanner.rs`. That code is unchanged.

No token, span or public item changed. The unterminated comment's span and an unclosed string in `string_parts` had no test; both have one now.

**Speed**, before and after, three alternating rounds over the benchmark's 34 cases: lexing 1% and parsing 0.6% faster, about the size of the noise.
