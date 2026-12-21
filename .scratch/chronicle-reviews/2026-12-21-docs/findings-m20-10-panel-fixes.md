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

## Second audit (another source), checked 21 December 2026

A separate audit of the docs, tickets and crates reported more items. Each was checked against the files. The four that hold are below, most serious first, followed by those that do not.

### 4. Ticket M22-02 is blocked by a file that moved (stale reference)

- `.scratch/chronicle-m22-binding/issues/02-binding-reads-semantic-models.md:5`: "Blocked by: chronicle-m20-base/06, chronicle-m20-base/17, chronicle-m20-base/10, chronicle-m21-project/03".
- Ticket 10 is now at `.scratch/chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`. The M20 tickets that named it (04, 07, 11, 16, 19) note "(10 is resolved and archived: …)", but M22-02 does not. A frontier scan (`docs/agents/issue-tracker.md:28-29`) cannot find the file there.

Proposed fix: add the same note to M22-02's `Blocked by` line.

### 5. Resolved tickets 01, 02 and 09 are not archived (ticket against decision)

- `rust/crates/chronicle/decisions.md:177` (D69): "Resolved tickets are archived unchanged in `.scratch/chronicle-archive/`."
- `.scratch/chronicle-m20-base/issues/01-rename-standard-to-ansi.md`, `02-syntax-hook-tracer.md` and `09-groom-dialect-layer-split.md` are `Status: resolved` and still in `issues/`. Tickets 10 and 22 to 26 are archived. `docs/agents/issue-tracker.md:12` says only that resolved tickets "may be moved", but D69 is the stricter rule.

Proposed fix: `git mv` the three tickets into `.scratch/chronicle-archive/chronicle-m20-base/issues/`. Add the archive note to the `Blocked by` lines that name them: 02 (on 01), 09 (on 02), and 04, 05 and 08 (on 01). On its own, a resolved blocker is not stale: a ticket is unblocked when every file it lists is resolved (`issue-tracker.md:28`). So those lines need changing only once the files move.

### 6. Roadmap's "Built and verified" list is out of step with the archive (stale reference)

- `rust/crates/chronicle/roadmap.md:7`: "(M0 to M5, M6-01, M6-02, M7-01, M20-01, M20-02; tickets in `.scratch/chronicle-archive/`)".
- M20-01 and M20-02 are not in the archive (finding 5). M20-09, M20-10 and M20-22 to M20-26 are built, and the M20 row says so (`roadmap.md:47`), but this list leaves them out.

Proposed fix: "M20-01, M20-02, M20-09, M20-10, M20-22 to M20-26". This becomes true once finding 5 is applied.

### 7. Seven library crates lack R4's lint attribute (claims match the code)

- `rust/crates/chronicle/conventions.md:42` (R4): "Library crates carry `#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]` with a reasoned `#[allow]` at each documented invariant."
- The attribute is missing from `src/lib.rs` in `chronicle-diagnostics`, `chronicle-types`, `chronicle-views`, `chronicle-dialects`, `chronicle-cli`, `chronicle-dialect-testing` and `chronicle-benchmark`. The other audit named only the first four. The workspace lints (`rust/Cargo.toml:171`) do not cover the gap. The gap predates M20-10: none of the seven had the attribute at f6e6f3a.

Proposed fix: add the attribute to each, run clippy, and give each `unwrap`/`expect` it flags in non-test code either a reasoned `#[allow]` or an error. This is code work, so it could go in a ticket rather than this change.

### Not findings

- "Blocked by 01 is stale" in 04, 05 and 08: a resolved blocker unblocks (`issue-tracker.md:28`). It becomes stale only if 01 moves (finding 5).
- `README.md:27`, "The parser half is complete": this does contradict "Claims match the code", but it is already open work in `.scratch/chronicle-m20-base/issues/14-measured-coverage-in-readme.md`, which quotes the line. No new action.
- The audit's other items report no problem: the transitional state (binder to catalog, the closed `DataType`, the SCAFFOLD markers), the layering, and error and panic hygiene.

Outcome, 21 December 2026: the user approved 4 to 7, and all four are applied.

- 4: M22-02 carries the archive note.
- 5: 01, 02 and 09 are moved with `git mv`. The archive note is on 04, 05 and 08, and on M21-01, which also names 01. The links in `spec.md` point into the archive. The archived tickets themselves are unchanged (D69): their `Blocked by` lines still resolve inside the archive.
- 6: the roadmap list is updated.
- 7: the seven crates have the attribute. Clippy flagged one site, `chronicle-benchmark/src/lib.rs` `load`, which reads corpora built in with `include_str!`; it has a reasoned `#[allow]`.
