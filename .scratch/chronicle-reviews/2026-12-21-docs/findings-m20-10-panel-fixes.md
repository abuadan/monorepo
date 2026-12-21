# Doc review, 21 December 2026: the M20-10 panel fixes

Scope: the text changed while applying the review panel's findings (`m20-10-panel/judge.md`), after `findings.md` reviewed the M20-10 docs:

- decisions.md D74 (J10, and `.extends(&ansi::dialect())` from J14)
- design.md, the `Dialect::builder` example (J14)
- roadmap.md, the verification count
- chronicle-language/KEYWORDS.md, "Non-reserved words" (J3)
- `.scratch/chronicle-m20-base/issues/12-ansi-as-a-dialect.md`: Touches, Done when, Docs, Comments (J5, J7, J8, J16)
- `.scratch/chronicle-m20-base/issues/07-lowering-hooks-postgres.md`: Touches, Comments (J15)
- `.scratch/chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`: the scaffold bullet and the Answer (J5)
- the doc comments changed in code: `Syntax`'s `PartialEq`, `Dialect::type_spellings`, `Dialect::syntax`, `NameRulesBuilder::quoted_path`, the SCAFFOLD markers

These were checked against D21, D74, D82, D90, D91, R14, conventions.md "Writing documents and tickets", the open M20 tickets and the code.

No decision contradicts another decision. The code claims hold:

- `Construct::Type` is built only at `chronicle-authoring/src/dialect.rs:570, 574`.
- `NotCheckedReason` derives `PartialEq`.
- `ansi::words()` is built from `Keyword` and `NON_RESERVED`.
- Both roadmap counts match today's runs: 595 tests in 43 binaries, and 30 Bazel targets.
- No doc still shows `extends` taking a dialect by value, apart from ticket 09's grooming record and ticket 10's resolved text, whose Answer records the change.

Three findings, most serious first.

## 1. D74 now holds state (one purpose per document)

- `rust/crates/chronicle/decisions.md:49` (D74): "starts from the common lexical set alone (D91), as SQLite will from M20-12 (until then it extends `ansi`)". This came from J10 in this session.
- `rust/crates/chronicle/conventions.md:29`: "decisions.md says what is decided, design.md how it is built and why, roadmap.md when and what state". No other D-entry carries an "until Mn" note. The same entry's *Replaces* line already lists "SQLite extending ANSI's hooks" as superseded.
- The state is already recorded where it belongs, in code: `chronicle-dialects/src/sqlite.rs:113`, "SQLite extends ANSI until 12 makes it register ANSI's constructs one by one (D74)". design.md's "Where the code is today" (`design.md:225`) does not mention SQLite.

Proposed fix: state the decision without tense in D74: "or starts from the common lexical set alone (D91), as SQLite is built to". Add to `design.md:225`: "SQLite extends `ansi` until M20-12 makes it register ANSI's constructs one by one (D74)." This still meets J10's concern, which was that D74 read as current fact.

## 2. Ticket 12 asks for a state clause in D90 (one purpose per document)

- `.scratch/chronicle-m20-base/issues/12-ansi-as-a-dialect.md:43`: "Add an \"until M20-12\" clause now if D90 is touched first; once this ticket lands, check D90 holds with no exception (M20-10 review, J16)".
- `conventions.md:29` (as above). `design.md:225` already records the exception: "ANSI's parts sit in the parser's scaffold `ansi` module".

Proposed fix: "- D90: once this ticket lands, check that \"the parser engine … holds no SQL words\" holds with no exception. Until then, design.md's \"Where the code is today\" records the scaffold (M20-10 review, J16)." This closes J16 with no edit to D90.

## 3. Ticket 10 names a file that does not exist (stale reference)

- `.scratch/chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md:25`: "its lexing (`ansi_lexical.rs`)". The same sentence now also names authoring's `ansi_lexical` re-export (J5), so the two names can be confused.
- The code: the file is `rust/crates/chronicle-parser/src/ansi/lexical.rs`; there is no `ansi_lexical.rs`.

Proposed fix: "its lexing (`ansi/lexical.rs`)".

## Outcome

21 December 2026: the user approved all three fixes, and they are applied as proposed.
