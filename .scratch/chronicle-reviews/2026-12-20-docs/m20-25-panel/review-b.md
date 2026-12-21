# Review B: M20-25 (fit with design, decisions, conventions)

Ran: `cargo test --locked` for chronicle-lexer, -parser, -dialect, -dialects (all pass), `cargo doc --no-deps` (lexer, parser; clean), `cargo fmt --check` (clean). Not run: clippy, bazel, the whole workspace.

## Checked out (no finding)

- Lexer stays free of any specific form/dialect name. `scanner::identifier_content` and `QuotedIdentifierShape::content` only pass through the declared value; no "U&" literal in lexer non-test code.
- Separation holds: the lexer decides which prefix/content a token has; the parser's `unicode_rest` reads `content()` and no longer compares spelling. `grep` for spelling comparisons of a prefix in chronicle-parser and chronicle-ast finds only the grammar keyword `UESCAPE` (`nth_is_word`), which is grammar, and tests.
- `IdentifierPrefix::new(spelling, content)` has no default; all built-in declarations (ansi, postgres) and test configs state it. Sqlite/Snowflake declare no identifier prefixes.
- `CheckedContent::of` mapping `UnicodeEscapes` to `None` is true to the code (escapes are checked in `unicode_escapes`); no new variant, as the ticket says.
- Naming is consistent (`StringContent`/`IdentifierContent`, `content()` accessor on both shapes).
- Test covers the ticket's Slice: `UE` string/name decodes, bad escape reported once at the escape, `U&` declared `Text` is not decoded (and `UESCAPE` after it is an unexpected token).
- Docs are in the right documents: decision text only in decisions.md, state only in roadmap ("25, built; in review"), crate-mechanics in LEXING.md. Doc claims I cross-checked against code are true: LEXING.md line 63 and Types table, GLOSSARY "Token shape", design.md parser row, `CheckedContent` docs.

## Findings

1. **minor** — `rust/crates/chronicle-lexer/src/scanner.rs` (`identifier_content`, ~line 453-461)
   `.map_or(IdentifierContent::Text, ...)` silently turns "head not found among declared prefixes" into `Text`. The doc says "or `Text` for none", but the function is also reached with a non-empty head that no declared prefix matches; today `Quoted::new` only joins a declared prefix, so it cannot happen, but a future change would silently read an undeclared prefix as plain text. Rule: "When the dialect does not say what something is, say so. Flag it rather than guess at it, default it". Fix: branch on `head.is_empty()` (unprefixed → `Text`, the documented content of an unprefixed identifier) and for a non-empty head find the prefix with the same invariant stated (`expect`-style with an R4 reasoned allow, or return `Option` and let `Quoted::new` decline). Same pattern already exists in `string_head`, so low urgency.

2. **minor** — `rust/crates/chronicle/decisions.md:68` (D91, "Declared choices")
   The retained sentence "Settled with M20-22: `UESCAPE` is grammar, and only the `U&` prefix is lexical" now reads against the new sentence two lines earlier ("`U&` is an ordinary prefix that declares `UnicodeEscapes`"). "Only the `U&` prefix is lexical" is the exception-style wording M20-25 removes. Also the new sentence cites a ticket (M20-25) where decisions are cited by D-number; M20-22/24 already appear there, so this matches precedent, but the history ("Settled with M20-22") and the current rule are now interleaved in one bullet. Fix: reword the M20-22 sentence to "`UESCAPE` is grammar; `U&` is a declared prefix like any other" or drop "only the `U&` prefix is lexical"; keep the rule sentence once.

3. **minor** — `rust/crates/chronicle/GLOSSARY.md` (near "Token shape", line ~74)
   "Content kind" (`StringContent`, `IdentifierContent`: what a declared prefix says its content is) is now the load-bearing term in D91, LEXING.md and the parser docs, but only appears inside the "Token shape" definition. Convention: GLOSSARY.md is "for a new or changed term". Fix: add a **Content kind** (or **Declared prefix**) entry: "What a declared prefix says its literal holds (`Text`, `Hex`, `Bits`, `UnicodeEscapes`; for names `Text` or `UnicodeEscapes`). Declared by the dialect, never read from the prefix's spelling. The lexer carries it in the token's shape; the parser checks by it (D91)." Judgment call, hence minor.

4. **nit** — `rust/crates/chronicle-parser/src/unicode.rs:6` and `:133-134`
   Doc lines were joined and are now far over the file's ~100-column wrap (line 6 is ~140 chars; line 133 ~130). rustfmt does not wrap comments, so `fmt --check` is silent. Fix: rewrap both comment paragraphs.

5. **nit** — `rust/crates/chronicle-lexer/src/lib.rs:1587` (test `lexical_config_tests` config)
   Declares string `U&` as `StringContent::Text` but identifier `U&` as `UnicodeEscapes`. A mixed declaration no real dialect would make; it reads as an oversight when the ticket's point is that `U&` declares `UnicodeEscapes` for both. (line 1282's `U&` `Text` is the pre-existing sibling.) Fix: make the string one `UnicodeEscapes` unless a test there relies on `Text`.

6. **nit** — `rust/crates/chronicle-parser/src/grammar/name.rs` (`unicode_escapes`) vs `unicode.rs` (`unicode_rest`)
   The kind gate lives only in `unicode_rest`; `unicode_escapes` matches shapes by variant first and relies on the constructors to return `None`. Correct and not a double decision, just worth knowing: the "is it Unicode" fact is decided in exactly one place. No change needed.

7. **nit** — ticket status: `.scratch/chronicle-m20-base/issues/25-unicode-escapes-as-content-kind.md` still says `Status: open` while roadmap says "built; in review". Matches how M20-24 was handled (moved on commit), so only flag if you expect the status line updated now.

No important findings.
