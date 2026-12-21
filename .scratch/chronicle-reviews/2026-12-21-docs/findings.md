# Doc review: M20-25 fixes and M20-26 (21 December 2026)

Scope: uncommitted changes against `HEAD` (517f316) made since the 20 December review (`2026-12-20-docs/findings-m20-25.md`):

- D91 (`decisions.md:68`), with "only the `U&` prefix is lexical" dropped;
- the new "Content kind" entry in `GLOSSARY.md`;
- `spec.md` notes and the ticket list;
- the new ticket `issues/26-unicode-escapes-with-backslash-quotes.md`;
- the `unquoted` doc comment in `chronicle-ast/src/lower.rs`.

The review panel's files (`2026-12-20-docs/m20-25-panel/`) are records of the review, so they were not checked.

Nothing contradicts a decision. Three minor findings, most serious first.

## 1. A doc against the code: the GLOSSARY says only hex is checked

- `rust/crates/chronicle/GLOSSARY.md` (Content kind): "the parser checks hex digits and decodes Unicode escapes by the kind on the token's shape".
- `rust/crates/chronicle-parser/src/grammar/name.rs`, `check_content`: it checks `CheckedContent::Hex` and `CheckedContent::Bits`.

Fix: write "the parser checks hex and bit digits and decodes Unicode escapes by the kind on the token's shape".

## 2. Missing: LEXING.md does not list the gap M20-26 fixes

- `rust/crates/chronicle-lexer/LEXING.md:107`, "Where the code is today": "These are the departures from the above, each with the ticket that fixes it."
- `.scratch/chronicle-m20-base/issues/26-unicode-escapes-with-backslash-quotes.md`, Goal: a dialect can declare `UnicodeEscapes` with `DoubledOrBackslash`, and `decode` misreads it. Conventions "Flag the unknown" says a combination nothing defines is refused.

Fix: add a bullet to that section: "A string prefix may pair `UnicodeEscapes` with backslash-escaped quotes, which the parser's decoding misreads, so the pair is not refused. Fixed in M20-26."

## 3. One purpose per document: "is next" in spec.md is state

- `.scratch/chronicle-m20-base/spec.md:31`: "26 (no Unicode escapes with backslash-escaped quotes) follows 25 and is next."
- `rust/crates/chronicle/conventions.md:29`: "roadmap.md when and what state"; "Each ticket's `Blocked by` line is the source of truth" (the same note in `spec.md:31`).

Fix: drop "and is next". The order already says 26 follows 25, and 26's `Blocked by` line says the same.

## Checked, nothing failed

- D91 now states the rule once ("A prefix's meaning is its declared content, with no exception"). The sentence the panel flagged is gone, and nothing else in the bullet contradicts it.
- Ticket 26 against the code:
  - `check_word_prefix` exists (`chronicle-lexer/src/config.rs:66`), and the dialect build runs it (`chronicle-dialect/src/syntax.rs:169`). That is the pattern the ticket names.
  - The example `SELECT UE'it\'s!0061' UESCAPE '!'` parses with no error (checked with the panel's probe).
  - `UE'it''s!0061'` decodes to `it'sa` by `decode`'s doubled-quote rule.
- Ticket 26 against decisions: option 1, the build failure, follows "flag the unknown" and D91's build-time checks. Recording the ruling in the ticket's Decision section adds no new D-entry, and none is needed, because no decided rule changes. Whether to add a sentence to D91 is left to the build, as the ticket's Touches says.
- The `unquoted` doc comment in `lower.rs` matches the code: `Text` names are unquoted after their prefix, and `UnicodeEscapes` names are decoded.
- The spec's ticket list links ticket 26, and the file exists.

## Outcome

On 21 December 2026 the user ruled that all three fixes be applied as proposed, and they were.
