# Review A: M20-25 (correctness and code)

Ran: `cargo test --locked --workspace --exclude chronicle-benchmark` (all pass), `cargo clippy --locked --all-targets --workspace --exclude chronicle-benchmark -- -D warnings` (clean), `cargo fmt --check` on touched crates (no diff). Bazel not run.

## Checked out

- Done-when 1 (every declared prefix states its content): `IdentifierPrefix::new` takes `IdentifierContent` with no default; ansi, Postgres and every test config were updated, and it compiles. `every_declared_identifier_prefix_states_its_content` pins all four built-in dialects.
- Done-when 2: `unicode_rest` (parser/src/unicode.rs:247-263) matches on `string.content()` / `name.content()` and the spelling comparison is gone. The `UE` test decodes `UE'\0061'`, `ue'!0061' UESCAPE '!'` and `UE"..."`, and reports `\00zz` at the escape (R8) for both string and name. `U&` declared as `Text` is not decoded, and a `UESCAPE` after it is an UnexpectedToken. Reverting `unicode_rest` to the spelling check would fail the UE cases, and reverting to "any prefix" would fail the `U&`-as-Text case, so the test is honest.
- Done-when 3: grep of chronicle-parser and chronicle-ast finds no `"U&"` comparison outside tests and doc examples. `lower.rs::unquoted` goes through `UnicodeLiteral::identifier(.., shape)`, so it follows the shape. The remaining `nth_is_word(0, "UESCAPE")` is grammar, which the ticket keeps.
- Can a shape carry `UnicodeEscapes` without a prefix? Not through the lexer: `identifier_content` returns `Text` when no declared prefix matches, and a string with no prefix gets `Text` from `string_head`. Neither shape's constructor is public, so a shape cannot be built another way. If `unicode_rest` ever got `UnicodeEscapes` with no prefix, `string.prefix(text)?` would give `None` and the token would not be decoded.
- `CheckedContent::of` returns `None` for `UnicodeEscapes`, and the ticket asks for no new variant. The `error.rs` doc is accurate.

## Findings

1. **minor** - chronicle-parser/src/tests.rs:4132-4201: the new test has no continued-string case. `UnicodeLiteral::string` joins parts through `string_parts`, so `UE'a'\n'\00zz'` (the error must sit in the second part, at its escape, in R8 terms) and `UESCAPE` after a continued string are only covered for `U&`, by older tests that never exercise the new content-kind path with a non-`U&` spelling. The ticket's slice and this review's brief both name continued strings. Fix: add `SELECT UE'a'\n'\00zz'` (ansi allows continuation) asserting the span is the escape in the second part, and a valid continued `UE` string.

2. **minor** - chronicle-ast/src/lower.rs (~730-760 tests): no lowering test uses a non-`U&` spelling. `unquoted` reads the shape, but only `U&` names are tested there. A regression to a spelling check in lower.rs would pass every test. Fix: lower `SELECT a FROM UE"d\0061t"` in a `UE`-declared dialect and assert the value `data`. Also assert that in the UE-test dialect, `U&"x"` (declared `Text`) lowers to its raw quoted text rather than being decoded.

3. **minor** - chronicle/decisions.md D91 (the "Declared choices" bullet): "Settled with M20-22: `UESCAPE` is grammar, and only the `U&` prefix is lexical" now reads against the same bullet's earlier sentence that `U&` is an ordinary declared prefix. Nothing "only `U&`" is lexical any more. Fix: "`UESCAPE` is grammar, and `U&` is an ordinary declared prefix" (conventions.md: "Rewrite, don't patch"). Not verified against the full doc; I read only the diff.

4. **nit** - chronicle-parser/src/unicode.rs:3-6, 104, 133: the doc comments were edited by hand and left over-long (line 6 is about 170 characters; 104 and 134 also exceed 100). rustfmt does not wrap comments, so `cargo fmt` stayed silent. Rewrap them.

5. **nit** - chronicle-lexer/src/lib.rs:1586-1590 (`lexical_config_tests`): the string prefix `U&` is declared `StringContent::Text` while the identifier prefix `U&` is `UnicodeEscapes`. It is harmless there, but it contradicts what the change teaches and could mislead the next reader. Declare the string one `UnicodeEscapes` too.

6. **nit / design question** - `IdentifierContent` (`Text`, `UnicodeEscapes`) is a second enum that duplicates two variants of `StringContent`. It earns its place: an identifier cannot be `Hex` or `Bits`, and a shared `PrefixContent` would admit those states, which breaks R14 ("a type that admits a state the code calls impossible is split"). The ticket allowed either. The cost is that `IdentifierContent::Text` has only the odd case of a prefix declared as plain text (used only by the UE test and the config test), and a future `UnicodeEscapes` meaning change must be made in two places. I would keep it as written.

7. **nit** - a dialect can declare `UnicodeEscapes` with `Escapes::DoubledOrBackslash`. `UnicodeLiteral::decode` assumes doubled quotes only (`closed_body_len` and the `ch == quote` branch), so a backslash-escaped quote would be read inconsistently with the lexer's extent. No built-in dialect does this, and the ticket does not require a guard. If you want one, reject the combination in `StringPrefix::new` (with a test) or note it in the config docs.

8. **nit** - `identifier_content` uses `find` on `identifier_prefixes`, so a duplicate declared spelling resolves to the first with no error. This matches how string prefixes already behave, so it is not new. Mentioned only for completeness.

No important findings. The change meets all four "Done when" items. The gaps are test breadth (1, 2) and one stale sentence in D91 (3).
