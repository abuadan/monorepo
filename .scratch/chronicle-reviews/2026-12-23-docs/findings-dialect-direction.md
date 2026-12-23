# Doc review: dialects of real databases list what they have (23 December 2026)

Change review of the direction change, against 90ddeba. In scope: D43, D73, D74, D82, D86, D90; design.md "The dialect model", "The parser engine" and "Where dialects live"; GLOSSARY.md "ANSI SQL"; roadmap.md's table of differences, open questions and known gaps; M20's spec; M20-03, 07, 20, 21, 28 and the new 30. Read against D21, D23, D68, D69, D91, the fallbacks, KEYWORDS.md, LEXING.md, the benchmark README, the hardening tickets that name M20-03, and `.scratch/chronicle-later/spec.md`.

## For a ruling

The user accepted all four proposals on 23 December 2026. 1 and 3 are made; 2 and 4 are in M20-07 and M20-03.

**1. Where a dialect author finds the shared parsing functions.** Decision against decision.

- D74: authoring "re-exports the hook traits and language data types, so an author works in authoring alone (D90)".
- D90, "Assembly" (new): "the parsing functions its hooks are built from are a public part of what authoring's users can call". They stand in `chronicle-dialects` (`ansi::parts` and its neighbours), which is above authoring, so authoring cannot offer them.
- Proposed: D90 says "and the parsing functions its hooks are built from are public there". D74's "so an author works in authoring alone" becomes "so an author needs authoring alone, and `chronicle-dialects` only to use another dialect's hooks or parsing functions".

**2. Whether a hook also holds its lowering.** Ticket against decision.

- D21: "One hook per construct holds its parsing and its lowering".
- M20-07: "A hook with a core kind is lowered by its kind, in `chronicle-ast`, and needs no `LowerHook`". It says it amends D90 only.
- Proposed: 07 amends D21 and D90 when it lands. Until then the decisions stand as they are.

**3. "Test oracles".** Decision against decision.

- D86: "Reference engines are optional differential test oracles, never a runtime dependency." conventions.md (rule list, corpus) and the benchmark README, "Corpus layout", repeat it.
- D86 (new): "Tests read the lists and never a database." D74: "no test or build depends on one".
- Proposed: "Reference engines are optional oracles during development, never a dependency of a test, a build or a running Chronicle.", and the README's "optional test oracles" becomes "optional oracles during development".

**4. The example dialect teaches the old way.** Doc against decision.

- D74 (new): "`.extends` is for variants". `ansi` is "not a base" (D43).
- `dialect` in `acme-dialect/src/lib.rs`, the example of a user's own dialect: `.extends(&ansi)`.
- `acme` is not a real database, so no rule is broken, but it is what an author copies. Proposed: M20-03, whose test dialect must stand in another crate, makes `acme-dialect` that dialect, listing its constructs.

## For the hardening session

**5. Hardening-21 points at work 03 no longer has.** Stale reference.

- Hardening-21, "Owned already": "a dialect cannot remove an inherited ANSI expression form: `chronicle-m20-base/03` ("removing an inherited form")". "To place" proposes adding the shared catalog's types to 03.
- M20-03 no longer removes inherited forms. M20-30 covers both, the types included.
- Proposed: both lines name `chronicle-m20-base/30`. The file is that session's, so it is asked to change it.

## Corrected in the new text, no ruling needed

- roadmap.md said a word is blocked "everywhere or nowhere"; `query_words_as_names` is an exception and is now named.
- M20-21 gave every Postgres hook a `LowerHook`, against 07. Now only one whose node kind is Postgres's own.
- M20's spec gave the order "27 → 03" beside "03 follows 30". Now "27 → 28 → 30 → 03".

## Checked, nothing found

- No other open ticket, milestone spec or crate document says that a built-in dialect should extend `ansi`. Each crate document that says one does so today is right until M20-30.
- `.scratch/chronicle-later/spec.md` keeps the full Snowflake and its unverified readings; M20-30 part 2 is neither.
- No rule was edited and no crate added, so the check of rules in every crate was not run. No ticket was resolved or moved.
