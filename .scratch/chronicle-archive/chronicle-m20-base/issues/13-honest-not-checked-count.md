# M20-13 Count every clause lowering drops as not checked

Type: task
Status: resolved

## Goal

The CLI never reports SQL it did not look at as checked (conventions.md, "Claims match the code"; R15; D2). Today `lower_select` (in `chronicle-ast/src/lower.rs`) keeps only `FROM` and subqueries; the select list, `WHERE`, `GROUP BY`, `HAVING`, windows, `ORDER BY` and `LIMIT` are dropped without a count. So `chronicle --project "CREATE TABLE t (a int); SELECT nonexistent FROM t WHERE zzz = 1"` prints `0 part(s) not checked` and exits 0. Found by the review panel on 14 December 2026.

## Slice

The query above reports the select list and the `WHERE` clause as not checked, each at its exact span, and the count is 2.

## Touches

- `chronicle-ast`: in `lower_select`, every clause of a `SELECT` that is not lowered becomes an `Unknown(NotChecked)` part with its span; the same rule as `CREATE TABLE`'s column expressions (`lower_constraint` in `lower.rs`)
- `NotCheckedReason`: one reason that names the clause (a `Clause` enum, not a string, R13), replacing nothing until 06 gives each clause its place
- reason texts: drop the dead milestone numbers (`planned in M7-04`, `M6-03`) from the reason docs and from the user-visible messages in `chronicle-binder/src/not_checked.rs`, and its test that asserts `"M7-04"` in a message (in `not_checked.rs`'s tests); name the current ticket or nothing
- the same dead numbers elsewhere: `chronicle-cli/tests/project_command.rs` (`project_reports_not_checked_parts_without_failing` and `project_reports_a_where_subquery_as_not_checked` assert `"M7-04"` in stderr); in `chronicle-ast/src/lower.rs`, the comment in `lower_query` (M7-04, now M22-06) and the doc of `lower_constraint` (M8, now M23); `ColumnDef`'s doc in `chronicle-ast/src/lib.rs` (M8); the doc of the embedded Postgres models in `chronicle-cli/tests/check_command.rs` (M7, now M22). `NAME_RESERVED`'s "(M13)" goes with the scaffold `ansi` module in M20-12
- `chronicle-cli`: the count follows; no other change

## Notes

- 06 gives each clause its place in the owned AST; each of these parts then stops being counted, clause by clause, as its slice binds it (M22). This ticket only makes the count honest until then.
- Prefer a walk over the CST, as `unconsumed_subqueries` already does, so a clause added later cannot be forgotten.

## Done when

Tests first (conventions.md).

- the query above reports 2 parts not checked, the select list and the `WHERE` clause, tested by reason and span
- a generated test over the ANSI fixture: every significant token of every `SELECT` lies inside a lowered part or a not-checked part (nothing is dropped silently)
- no message, doc or comment in `chronicle*/src` or `chronicle*/tests` names a milestone before M20, apart from `NAME_RESERVED`, which M20-12 deletes

## Out of scope

- giving clauses their place in the owned AST (06); binding them (M22)

## Docs

- roadmap.md: remove the "dropped uncounted" row from "Where the code differs from the decisions"

## Answer

`lower_select` keeps every clause it does not lower as a `NotChecked` part at the clause's own span, with the new reason `NotCheckedReason::Clause(Clause)`. `Clause` names the part: `Quantifier`, `SelectList`, `TableAlias`, `Join`, `Where`, `GroupBy`, `Having`, `Window`, `OrderBy`, `Limit`. The slice's query reports `nonexistent` (the select list) and `WHERE zzz = 1`, 2 parts, exit 0.

- **A walk over the CST.** `unlowered_clauses` and `unlowered_in_from` (`chronicle-ast/src/lower.rs`) walk the children of `Select` and `FromClause`. A node of a kind they do not know is kept as `Other`, so a clause added later is counted, not dropped. `ORDER BY` and `LIMIT` after a bracketed select, `(SELECT 1) ORDER BY 1`, were dropped by `lower_query`; they are counted too.
- **Nothing is replaced.** A subquery or dialect syntax inside a clause stays a part of its own, beside the clause, with the reason it had. So `WHERE x IN (SELECT ...)` gives the `WHERE` part and the subquery part.
- **Dead milestone numbers** are gone from `chronicle*/src` and `chronicle*/tests`; messages name no ticket. Only `NAME_RESERVED`'s "(M13)" is left, for M20-12 (checked with `grep`).

Tests, with their red runs:

- `the_select_list_and_the_where_clause_are_reported_as_not_checked`, `every_clause_is_reported_at_its_exact_span` and `clauses_after_a_bracketed_select_are_reported` (`chronicle-binder/src/tests.rs`): red as a compile error, `Clause` did not exist. The first also ran red through the CLI: `project_counts_every_clause_it_does_not_check` (`chronicle-cli/tests/project_command.rs`) found no select-list note.
- `every_token_of_every_query_is_bound_or_reported_as_not_checked` (`chronicle/tests/lowering.rs`, new): red with ``ansi drops ["a", ",", "b", "WHERE", "c", ...] of `SELECT a, b FROM t WHERE c = 1 ORDER BY a` ``. It covers the ANSI fixture, the three other dialects' fixtures and eight further queries, and allows only `SELECT`, `FROM`, the commas between tables and the brackets around a query to stand outside a part. Since the round 1 review (J9) it starts at every query, not only at each `SELECT`, and `every_token_a_hook_parses_is_reported_at_every_place` checks a dialect with a hook at each place.
- `a_not_checked_part_is_a_note_that_names_the_part` (`chronicle-binder/src/not_checked.rs`): shown red by putting "(planned in M7-04)" back, then reverted.

No snapshot file changed. Counts in existing tests rose, because clauses are now counted: 6 in `project_command.rs`, 3 in `chronicle-binder/src/tests.rs`. `a_statement_without_subqueries_has_nothing_not_checked` asserted the old, dishonest count and is replaced by `only_a_subquery_outside_from_is_reported_as_one`.

Counts: `cargo fmt --check` clean; `cargo test --locked` 634 passed, 0 failed, 0 ignored, in 44 test binaries (629 in 43 before); `cargo clippy --locked --all-targets -- -D warnings` clean; `cargo doc --locked --no-deps` clean; `bazel test //rust/crates/...` 32 of 32 pass.

Deviations: a table's alias is counted (`TableAlias`), because the second "Done when" leaves no token out and no analysis reads an alias yet; a join is one part over the whole `JOIN ... ON ...`, although its table is bound, because its kind and condition stand on both sides of the table. The generated test is in the facade crate, because `chronicle-ast` cannot depend on the dialects; `chronicle-dialects/BUILD.bazel` exposes the fixtures to it.
