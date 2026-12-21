# Full audit of the Chronicle docs and tickets, 21 December 2026

Mode: full audit (`chronicle-doc-review`), after the M20-10 fixes and before they are committed.

## What was covered

- **Read in full:** `decisions.md`, `conventions.md`, `roadmap.md`'s "Where we are" section, `design.md`'s crate map, dependency diagram and every "Where the code is today" passage, `LEXING.md`'s declared-choices and "Where the code is today" sections, and M20-13.
- **Checked by script across every doc and open ticket:**
  - markdown links;
  - D-numbers (all in D1–D91; the superseded D18–D20 are cited only inside D28);
  - R-numbers (all in R1–R16);
  - paths written in backticks;
  - `file:line` references;
  - the code names that the glossary, README, crate docs, design and roadmap use, checked against the source;
  - every claim an open ticket makes about "today", checked against the code.
- **Checked in code:**
  - R4's lint line in every crate;
  - the form of every R14 marker, and unmarked temporary code;
  - R1 (no umbrella error, no `anyhow`);
  - R12 (only the CLI and binaries print);
  - `[lints] workspace = true` and `lint_config` in every crate;
  - each crate's Bazel targets against its Cargo tests;
  - the crate map's dependencies against each `Cargo.toml`.
- **Corpus checks:** no resolved ticket is outside the archive, and no ticket in the archive is unresolved. The roadmap's "Built and verified" list matches the archive exactly. The blocker graph across 34 open tickets has no cycle.
- **Not read in full:** `GLOSSARY.md`, `README.md` and the open tickets' bodies. These were checked by the scripts above, not line by line. The archive was checked only for structure and links: it is a frozen record (D69), so wording that later decisions overturned is expected there.

## Findings

### 1. Bazel does not run the lexer's doc test, but the roadmap says it covers everything Cargo runs

Checks failed: claims match the code; D83.

- `chronicle-lexer/src/lib.rs`: the doc of `unquote_identifier` has a Rust example. `cargo test --doc -p chronicle-lexer` runs it (1 passed).
- `chronicle-lexer/BUILD.bazel` loads only `rust_library` and `rust_test`. It has no `rust_doc_test`.
- D83: "every crate's `BUILD.bazel` mirrors its Cargo targets, integration and doc tests included".
- roadmap.md, "Where we are": "30 test targets pass … They cover everything Cargo runs."

**Fix:** add a `rust_doc_test` to `chronicle-lexer/BUILD.bazel`, as the other crates with doc tests have, and bump the roadmap's target count to 31 after re-running.

### 2. The crate map says `chronicle_cli::run(registry)` exists

Check failed: claims match the code.

- design.md, crate map, `chronicle-cli` row: "commands, `chronicle_cli::run(registry)`, output formats (D59)", with the status "exists".
- `chronicle-cli/src/lib.rs`: `pub fn run() -> ExitCode` takes no registry. The registry is M20-04's open work (`04-cli-run-registry.md`).

**Fix:** set the status to "exists (`run()` with the built-in dialects; `run(registry)` in M20-04)", or name `run()` in the "owns" column until M20-04 lands.

### 3. M21-03's blocker line does not say ticket 10 is archived

Check failed: blocker lines resolve.

- `chronicle-m21-project/issues/03-layered-resolution-context.md`: its `Blocked by:` line names `chronicle-m20-base/10`, which is now in `.scratch/chronicle-archive/`. Unlike the other blocker lines that name it, this one has no archive note.

**Fix:** add the same note the others carry, `(archived: chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md)`.

### 4. Dead milestone numbers outside M20-13's Touches

Checks failed: stale references; one ticket per piece of work.

M20-13 already owns removing dead milestone numbers from `NotCheckedReason`'s docs and from the messages in `chronicle-binder/src/not_checked.rs`. Its Done-when says "no message or `NotCheckedReason` doc names a milestone before M20". It misses these places:

- `chronicle-cli/tests/project_command.rs`: `project_reports_not_checked_parts_without_failing` and `project_reports_a_where_subquery_as_not_checked` assert that stderr contains `"M7-04"`. They break the moment M20-13 changes the message, but the ticket names only `not_checked.rs`'s own test.
- `chronicle-ast/src/lower.rs`:
  - in `lower_query`, the comment "until M7-04 a query with a WITH is not checked". CTEs are now M22-06.
  - in the doc of `lower_constraint`: "nothing to check until M8". Types are now M23.
- `chronicle-ast/src/lib.rs`, `ColumnDef`: "types are analysed in M8" (now M23).
- `chronicle-parser/src/ansi/mod.rs`, `NAME_RESERVED`'s doc: "checking the full list is a lint rule (M13)". Lint is now M26, and the scaffold module goes in M20-12.
- `chronicle-cli/tests/check_command.rs`: the doc of the embedded Postgres models says "M7 checks across files" (now M22).

**Fix:** extend M20-13's Touches to the CLI tests and these comments, and widen its Done-when to "no message, doc or comment in `chronicle*/src` or `tests` names a milestone before M20". Leave `NAME_RESERVED` to M20-12, which deletes the module.

### 5. SQLite's `.extends` is temporary but has no SCAFFOLD marker

Check failed: rules hold in every crate (R14).

- `chronicle-dialects/src/sqlite.rs`, in `dialect()`: `// SQLite extends ANSI until 12 makes it register ANSI's constructs one by one (D74).`
- R14: "Temporary code is marked `// SCAFFOLD(Mn): remove when ...`." The comment also says "12" where it means M20-12.

**Fix:** `// SCAFFOLD(M20-12): remove when M20-12 makes SQLite register ANSI's constructs one by one (D74).`

### 6. design.md says two arrows are wrong today, but marks one

Check failed: stale references (a count).

- design.md, "Crate dependencies": "Two arrows are wrong today and are marked: the binder depends on the catalog, and D29 and D30 reverse that."
- The diagram marks one arrow, `binder -- "today; reversed by D29" --> catalog`. The catalog's dashed arrow to the binder is planned, not wrong.

**Fix:** "One arrow is wrong today and is marked: the binder depends on the catalog, which D29 and D30 reverse."

### 7. Two decisions record history

Check failed: one purpose per document (decisions.md says what is decided; D68 leaves old wording to git history).

- D43: "the code's dialect named `standard` became `ansi` (M20-01)".
- D91 cites the tickets that settled each point ("(M20-25)", "(M20-26)", "Settled with M20-22").

These are minor. D91's citations work as provenance, but D43's clause is history.

**Fix:** drop D43's clause; it is in the archived M20-01 and git history. Keep D91's citations, or rule them provenance and leave both alone.

### 8. A lexer invariant is guarded with `unreachable!`, not a split type (plausible)

Check failed: rules hold in every crate (R14: "A type that admits a state the code calls impossible is split, not guarded with `unreachable!`").

- `chronicle-lexer/src/lib.rs`: when building a token from `RawKind::Parameter`, `ParameterStyle::of(text)` returns `Option`, and the `None` arm is `unreachable!("the scanner emits a parameter only in a declared style")`.

**Fix (optional):** have the scanner carry the `ParameterStyle` in `RawKind::Parameter`, so that the lexer cannot see a parameter without one. This is a code change, and could be left to M20-16 (harden hooks) or a later lexer ticket.

### 9. Archived tickets' relative links broke when they moved (no fix)

Check failed: stale references.

- `chronicle-archive/chronicle-m05-simplify/spec.md` links `../../rust/crates/chronicle/{roadmap,design,conventions}.md`.
- `chronicle-archive/chronicle-m07-names/issues/01-unknown-table-tracer.md` links `../../../rust/crates/chronicle/design.md`.
- Archiving moved both one folder deeper, so the links no longer resolve.

D69 keeps archived tickets unchanged, so this is recorded, not fixed. If it matters, D69 could allow link-only repairs.

## Applied on the user's instruction during this audit

The user ruled that documents never point at code by line number. They should name the function, struct, enum, trait or impl, and a document's section. Applied:

- conventions.md, "Writing documents and tickets": a new rule, "Point at code by name, never by line number".
- `chronicle-doc-review`: findings cite the item or section instead of a line, and any `file:line` in a document or ticket is a stale-reference finding.
- Five references replaced:
  - M20-13: `lower_select` and `lower_constraint` in `lower.rs`. Both line ranges had already drifted.
  - M20-14: README.md's "Today" section. `README.md:27` already pointed one line too low.
  - M20-15: `MAX_DEPTH` in `parser.rs`.
  - research-q2-sql-clause-5: `Name::fold_text` in `key.rs`.
- Kept: the `file.sql:N` locations in the M22 and M27 specs and in README.md, because they are Chronicle's example diagnostic output, not citations.

## Outcome

The user ruled "apply all the findings". All nine are applied:

1. A `rust_doc_test` was added to `chronicle-lexer/BUILD.bazel`. The roadmap now says 31 Bazel targets.
2. The `chronicle-cli` row's status in the crate map now reads "exists as `run()` with the built-in dialects; `run(registry)` in M20-04".
3. M21-03's `Blocked by:` line now carries the archive note.
4. M20-13's Touches now name the CLI tests and comments. Its Done-when now covers messages, docs and comments in `src` and `tests`, apart from `NAME_RESERVED`, which M20-12 deletes.
5. SQLite's `.extends` now has the marker `SCAFFOLD(M20-12): remove when ...`.
6. design.md now says "One arrow is wrong today".
7. D43's history clause is dropped. D91's ticket citations are kept as provenance.
8. Test first: `scanner_gives_each_parameter_the_style_it_matched` failed to compile, since `RawKind::Parameter` carried no style. `RawKind::Parameter` now carries the `ParameterStyle` the scanner matched, and `ParameterStyle::of` and the `unreachable!` are deleted (R14).
9. D69 now allows repairing a relative link that a move broke. The same exception was added to `docs/agents/issue-tracker.md` and to the skill's corpus check. The links in the archived M5 spec and M7-01 are repaired.

Verification:

- `cargo test --locked`: 596 tests in 43 binaries pass.
- clippy with `-D warnings`: clean.
- `cargo doc`: clean.
- `cargo fmt --check`: clean.
- `bazel test //rust/crates/...`: 31 of 31 pass.
- No markdown link is broken in the docs, the open tickets or the archive.
