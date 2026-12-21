# M20-26 Unicode escapes never pair with backslash-escaped quotes

Type: task
Status: resolved
Blocked by: none (25 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/25-unicode-escapes-as-content-kind.md`)

## Goal

After M20-25, a dialect can declare a string prefix with `StringContent::UnicodeEscapes` and `Escapes::DoubledOrBackslash`. The lexer then ends the string by the backslash rule, but `UnicodeLiteral::decode` (and `closed_body_len`) in `chronicle-parser/src/unicode.rs` know only doubled quotes. The two disagree on the same text. In a test dialect that declares `UE` this way:

- `SELECT UE'it\'s!0061' UESCAPE '!'` parses with no error;
- `decode` reads the `'` in `\'` as the first of a doubled pair and swallows the `s` after it, so the value is `it\'a`, not `it's` followed by `a`;
- where the swallowed character is the escape character, a bad escape after it goes unreported.

This is reachable since M20-24, which let a `U&` prefix declare backslash escapes, and M20-25 made it reachable for any spelling. No built-in dialect declares the pair. `Hex` and `Bits` content do not have the gap, because `check_content` reads the parts through `string_parts`, which follows the shape's escapes.

Found by the M20-25 review (`.scratch/chronicle-reviews/2026-12-20-docs/m20-25-panel/judge.md`, finding 8).

## Decision

Ruled by the user on 21 December 2026: option 1. Two ways to close it were weighed, and each follows a rule already in place:

1. **The dialect build fails for the pair** (chosen). A dialect that declares `UnicodeEscapes` with `DoubledOrBackslash` gets a build error that names the prefix, as a word prefix that conflicts with the common set does (D91, `WordPrefixConflict`). The pair is ambiguous, because a backslash may be both the quote escape and the default Unicode escape character (`\`). The standard has no such pair (SQL:2023 5.3 SR3, SR11), and no counted dialect has it either. "Flag the unknown" (conventions.md, Fallbacks): a combination nothing defines is refused, not guessed.
2. **`decode` follows the shape's escapes.** `UnicodeLiteral` takes the parts from `string_parts` and unescapes `\'` before it decodes Unicode escapes. This defines a meaning for a pair that no source defines.

## Slice (option 1)

A test dialect that declares `StringPrefix::new("UE", StringContent::UnicodeEscapes, Escapes::DoubledOrBackslash)` fails to build, with an error naming `UE` and the two declared choices. The same prefix declared with `Escapes::Doubled` builds, and `UE'it''s!0061' UESCAPE '!'` decodes to `it'sa`.

## Touches

- **Lexer** (`config.rs`): the check, beside `check_word_prefix`, with an error type that says which prefix and why.
- **Dialect build:** the builder runs the check, as it does for word prefixes.
- **Docs:** LEXING.md (prefixed literals), and D91 only if the user's choice adds a rule.

## Done when

Tests first (conventions.md).

- the slice above, failing first
- every built-in dialect still builds, and no declared prefix changes
- a test pins the decoded value of a doubled quote inside a Unicode string (`UE'it''s'` is `it's`)

## Out of scope

- decoding string values for lowering (M23's notes)
- Postgres surrogate pairs (roadmap, Known gaps)

## Answer

Built in e5bdadf (21 December 2026). `StringPrefix::check` refuses `UnicodeEscapes` with backslash escapes (`StringPrefixConflict`), and building a dialect runs it; since M20-10 it runs through `LexicalConfig::check`, which replaced `check_word_prefix`. D91 states the rule. `chronicle-parser/src/tests.rs` pins `UE'it''s'` as `it's`.
