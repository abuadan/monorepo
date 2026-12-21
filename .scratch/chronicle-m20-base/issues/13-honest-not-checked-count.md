# M20-13 Count every clause lowering drops as not checked

Type: task
Status: open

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
