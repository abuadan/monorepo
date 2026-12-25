# Hardening-16 Lexer types that cannot be wrong

Type: task
Status: resolved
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
2. A validated `LexicalConfig`; then `Token`'s private fields, as a commit of its own after M20-31 part 2
3. Surrogate pairs, once ruled

## Done when

Tests first (conventions.md); token snapshots unchanged.

## Docs

- `chronicle-lexer/LEXING.md`; roadmap.md known gaps; D91 if ruled

## Answer

Built on 23 December 2026.

**Part 1, defects on tokens.** The finding was real in shape, not in behaviour: eleven functions returned a kind and an optional error, and only two of them could ever give one.

- `RawKind::BlockComment` holds a `CommentEnd` (closed or unterminated), and `RawKind::Unknown` means an unexpected character by itself. `RawToken` has no error field any more; `Lexer::next_token` reads the error from the kind.
- `continuation_gap`, `one_string_extent` (now `closed_part_len`) and `string_part_ranges` (now `closed_string_parts`) return an `Option`. What the `false` came with was never used.
- Unterminated strings and quoted names, and malformed numbers and words, are found when the token is classified (`classify_candidate`), not in `scanner.rs`. That code is unchanged.

No token, span or public item changed. The unterminated comment's span and an unclosed string in `string_parts` had no test; both have one now.

**Speed**, before and after, three alternating rounds over the benchmark's 34 cases: lexing 1% and parsing 0.6% faster, about the size of the noise.

**Part 2, a validated `LexicalConfig`.** Built on 24 December 2026, on M20-31 part 1.

- `LexicalConfig` stays the plain declaration a dialect writes. `CheckedLexicalConfig` is made from one by checking it (`TryFrom`), and `Lexer::new` takes only that, borrowed, so a parse no longer copies the configuration. `Syntax::checked_lexical` and `Dialect::checked_lexical` give the one a dialect was built with. The public `LexicalConfig::check` is gone.
- `StringPrefix::new` refuses Unicode escapes with backslash-escaped quotes (`InvalidStringPrefix`). `StringPrefix::check`, `StringPrefixConflict` and the `InvalidStringPrefix` variants of `LexicalConfigError`, `SyntaxError` and `DialectError` are gone: no such prefix reaches them. D91 says so now.
- `ParameterStyles` is a set of `DeclaredParameter`.
- A dialect that quotes names with `[ ]` and declares a symbol that starts with `[` fails to build (`BracketQuoteAndSymbol`), and the guess in `scanner.rs` is deleted. D91 records the rule. The lexer's test configuration and one test dialect declared both; the test now expects the refusal.

No token snapshot changed.

**Speed of part 2**, before and after, three alternating rounds: parsing about 10% faster (27 cases) and lexing about 37% faster (34 cases), because the configuration is no longer copied for each text.

**Part 3, surrogate pairs.** Ruled and built on 24 December 2026: each dialect declares whether a pair is one character (D91). `StringContent::UnicodeEscapes` and `IdentifierContent::UnicodeEscapes` hold a `SurrogatePairs`, so the choice exists only where Unicode escapes do and reaches the parser on the token's shape. `postgres` declares `OneCharacter`, `ansi` `Rejected`.

- The Postgres manual (4.1.1, 4.1.2.3) allows a pair in either escape form and combines it into one code point. It says nothing about a surrogate outside a pair. That is an error here in every dialect, at the surrogate, since it names no character. No Postgres server was there to check against.
- A pair counts only with nothing between its escapes. The parts of a continued string are one string, so a pair may cross them; the manual does not say so.
- The shape tables in `chronicle-dialects/tests/shapes.rs` show the choice beside `UnicodeEscapes`. No token kind or span changed.

**Speed of part 3**, before and after, two alternating rounds: no change beyond the noise (lexing 0.4% and 0.9% slower, parsing 0.1% faster and 1.1% slower).

**Part 2, `Token`'s private fields.** Built on 25 December 2026, on M20-31 part 2. `Token::text` and `Token::span` are methods, like `kind`, `shape` and `error`, so no code outside the lexer can give a token a text that its kind and shape were not read from. A doc test on `Token` shows that assigning to `text` does not compile. The readers changed only in spelling, and no test expects anything else.

**Speed of `Token`'s private fields**, before and after, two alternating rounds: no change beyond the noise (lexing 0.5% slower and 0.4% faster, parsing 0.1% and 0.8% slower).
