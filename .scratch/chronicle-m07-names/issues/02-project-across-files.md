# M7-02 Projects across files, in any order

Type: task
Status: open
Blocked by: chronicle-m07-names/01, chronicle-m07-names/08

## Goal

A file can be correct on its own and broken in context. Models are unordered (decided): check them in three passes, syntax, catalog, references.

## Slice

`chronicle --dialect postgres --project models/` with `orders.sql` and `revenue.sql`; removing `orders.sql` makes `revenue.sql` report "no file defines `orders`"; the same object created in two files is "defined twice" pointing at both.

## Touches

- `chronicle-cli` folder and repository walking (every `.sql`, recursively)
- parse every file in parallel with `rayon` (approved, decisions.md 6 December 2026; add it to the workspace dependencies in this ticket) (roadmap.md project analysis, pass 1); a file with syntax errors still contributes its other statements; the broken statement itself stays `Statement::Error` here, and what depends on it is `Unknown`, never a cascading error (decisions.md D9). Binding the parts of a broken statement that did parse is M7-11, not this ticket
- catalog fed by every file's definitions; second labels in another file via `SourceMap`

## Done when

Tests first (conventions.md).

- test: the same diagnostics for file lists in both orders
- test: "defined twice" with labels in both files, including `CREATE OR REPLACE`
- test: an `UnknownTable` diagnostic whose "did you mean" suggestion is defined in another file has a second label pointing into that file

## Notes

- M7-01's catalog has no statement order: `DROP TABLE t; CREATE TABLE t ...` gives two definitions and references come out `Ambiguous`, and a `CREATE TABLE t AS SELECT ... FROM t` resolves to itself. Give `SchemaChange` its sequence position here and handle `DROP`, so a reference resolves to the definition in force at that point (roadmap.md, known gaps).
- **Open (grooming item 6):** M9-01 also lists `SchemaChange` drop; which ticket owns `Drop` is not settled. Until it is, this ticket adds only what in-file ordering needs.

## Out of scope

- per-file `SET search_path` and temp tables (07)
- migrations (M9)

## Docs

- roadmap.md project analysis
