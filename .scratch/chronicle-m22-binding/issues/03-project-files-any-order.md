# M22-03 Project files in any order

Type: task
Status: open
Blocked by: chronicle-m22-binding/02, chronicle-m22-binding/09

## Goal

A file can be correct on its own and broken in context. Project files are unordered; statements inside a file run top to bottom (D79). Objects defined twice, and schema changes in project files, have one answer each (D34, D89).

## Slice

`orders.sql` creates `orders`; `revenue.sql` reads it. Removing `orders.sql` makes `revenue.sql` report "no file defines `analytics.orders`"; the same table created in two files is one error pointing at both; `ALTER TABLE orders ...` in `fix.sql` is "schema change in a project file: move it into the migrations set".

## Touches

- every file under the run's folder rules bound against every definition in the project, whatever the file order; second labels point into the defining file
- `Label` and `Edit` in `chronicle-diagnostics` hold a `chronicle_source::Span`, so that a label or a fix can name another file (left by Hardening-04)
- inside a file, statements apply top to bottom: `DROP TABLE t; CREATE TABLE t ...` gives one definition, and a reference resolves to the definition in force at that point; `SchemaChange` gets its position in the file and `Drop`
- temporary tables are scoped to their file and shadow a permanent table of the same name; Snowflake `TRANSIENT` is not temporary (D79)
- in a project file `CREATE OR REPLACE` is a definition, not a change (D79)
- **duplicate definitions** (D34): two project files defining one object is a correctness error naming both, identical definitions included (fix: keep one); where they differ, the object's facts are `Conflicting` and its dependents `Unknown(DependsOn)` with one root (09 supplies the states). Redefinition inside one file does not count.
- **schema changes outside migrations** (D89): a file not under a `migrations` rule that alters, drops or renames an object it does not define itself gets a correctness finding and the change is not applied; changes to an object the same file defines are applied top to bottom
- files under a folder rule with a `migrations` key are skipped by the base (D57); without `chronicle-migrations` (M27) objects they create are `Unknown(NoSource)` with the fix "enable migrations"

## Done when

Tests first (conventions.md).

- the same findings for file lists in both orders
- "defined twice" with labels in both files, for identical and for different definitions
- `DROP TABLE IF EXISTS x; CREATE TABLE x ...` in one file is clean; `ALTER TABLE x` in another file is the D89 finding and the column it adds is not visible
- a temp table shadows a permanent table only in its own file; `CREATE TEMP TABLE x; SELECT ... FROM x; DROP TABLE x;` is clean
- an unknown table whose "did you mean" suggestion is defined in another file has a second label there

## Out of scope

- `SET search_path` and `USE` inside a file (04); columns (05); views' derived columns (07)

## Docs

- design.md catalog (`SchemaChange`), `chronicle-ast` or `chronicle-binder` `//!` docs as needed
