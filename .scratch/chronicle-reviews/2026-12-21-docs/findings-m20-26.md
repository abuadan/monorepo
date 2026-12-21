# Doc review: M20-26 (21 December 2026)

Scope: the M20-26 change, unstaged on top of M20-25's staged work. `rust/crates/chronicle-lexer/LEXING.md` (prefixed literals, the types table, "Where the code is today"), `rust/crates/chronicle/roadmap.md` (M20 state), `.scratch/chronicle-m20-base/spec.md` (M20-25 link), M20-26's `Blocked by` line, M20-25 archived, and the code docs in `chronicle-lexer/src/config.rs` and `chronicle-dialect/src/dialect.rs`. Cross-checked against D90, D91, conventions.md (Fallbacks, R1, R3, one purpose per document), design.md's crate map, GLOSSARY.md (content kind, shape) and the M20 spec.

## Findings

### 1. The refusal is stated in LEXING.md but not in D91 (one purpose per document; minor)

- `rust/crates/chronicle-lexer/LEXING.md:63`: "A string prefix that pairs `UnicodeEscapes` with backslash escapes (`DoubledOrBackslash`) fails the dialect's build … so it is refused, not given a meaning."
- `rust/crates/chronicle/decisions.md:68` (D91, *Declared choices*) lists what a dialect build refuses about its lexing ("an operator or grammar rule that uses a symbol neither in the set nor declared is an error when the dialect is built (M20-22)"), but not this pair.

They don't contradict each other. But the rule exists only in a crate doc and a ticket, and a crate doc "records no decisions". The ticket says D91 changes only if the ruling adds a rule. Arguably it doesn't, since it applies the "flag the unknown" fallback, the way word-prefix conflicts are not listed in D91 either. Either reading holds.

**Ruled 21 December 2026: added to D91.** Proposed fix was: leave D91 as it is, or add one clause to *Declared choices* after the M20-25 sentence: "A string prefix that pairs `UnicodeEscapes` with backslash escapes is an error when the dialect is built, since a backslash would be both a quote escape and the default Unicode escape character (M20-26)."

## Checked, nothing failed

- **Decision against decision:** no D-entry changed.
- **Doc against decision:** LEXING.md's new sentence matches D91 (content kind, never spelling) and the ticket's ruling. design.md's lexer row ("each declared prefix's content kind and escape rule") and the GLOSSARY "content kind" entry are still true.
- **Fallbacks:** *separation*: the lexer defines the check (`StringPrefix::check`) and the dialect build runs it once, as with `check_word_prefix`; the parser does not check again. *Handed a dialect*: the check names no dialect. *Declared or common*: no new symbol or prefix. *Flag the unknown*: the undefined pair is refused, not given a meaning.
- **R1/R3:** `DialectError::InvalidStringPrefix { prefix, conflict }` follows `InvalidWordPrefix`: one variant per problem, with plain `Clone + Eq` data.
- **Stale references:** "Where the code is today" no longer lists M20-26. The spec links to M20-25 in the archive, and M20-26's `Blocked by` names the archived path. The archived M20-25 has no relative links to break.
- **State:** the roadmap says 26 is "built; in review", and the ticket still says `Status: open`, as M20-24 and M20-25 did until they were committed and archived.
- **Claims match the code:** the error names the prefix and both declared choices (tested in `chronicle-dialect/src/dialect.rs`). Every built-in dialect builds with its declared prefixes unchanged (`chronicle-dialects/tests/shapes.rs`).
