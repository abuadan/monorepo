# M20-13 Count every clause lowering drops as not checked

Type: task
Status: open

## Goal

The CLI never reports SQL it did not look at as checked (conventions.md, "Claims match the code"; R15; D2). Today `lower_select` (`chronicle-ast/src/lower.rs:408-433`) keeps only `FROM` and subqueries; the select list, `WHERE`, `GROUP BY`, `HAVING`, windows, `ORDER BY` and `LIMIT` are dropped without a count. So `chronicle --project "CREATE TABLE t (a int); SELECT nonexistent FROM t WHERE zzz = 1"` prints `0 part(s) not checked` and exits 0. Found by the review panel on 14 December 2026.

## Slice

The query above reports the select list and the `WHERE` clause as not checked, each at its exact span, and the count is 2.

## Touches

- `chronicle-ast`: in `lower_select`, every clause of a `SELECT` that is not lowered becomes an `Unknown(NotChecked)` part with its span; the same rule as `CREATE TABLE`'s column expressions (`lower.rs:283-331`)
- `NotCheckedReason`: one reason that names the clause (a `Clause` enum, not a string, R13), replacing nothing until 06 gives each clause its place
- reason texts: drop the dead milestone numbers (`planned in M7-04`, `M6-03`) from the reason docs and from the user-visible messages in `chronicle-binder/src/not_checked.rs`, and its test that asserts `"M7-04"` in a message (in `not_checked.rs`'s tests); name the current ticket or nothing
- `chronicle-cli`: the count follows; no other change

## Notes

- 06 gives each clause its place in the owned AST; each of these parts then stops being counted, clause by clause, as its slice binds it (M22). This ticket only makes the count honest until then.
- Prefer a walk over the CST, as `unconsumed_subqueries` already does, so a clause added later cannot be forgotten.

## Done when

Tests first (conventions.md).

- the query above reports 2 parts not checked, the select list and the `WHERE` clause, tested by reason and span
- a generated test over the ANSI fixture: every significant token of every `SELECT` lies inside a lowered part or a not-checked part (nothing is dropped silently)
- no message or `NotCheckedReason` doc names a milestone before M20

## Out of scope

- giving clauses their place in the owned AST (06); binding them (M22)

## Docs

- roadmap.md: remove the "dropped uncounted" row from "Where the code differs from the decisions"
