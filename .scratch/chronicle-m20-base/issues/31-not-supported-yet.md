# M20-31 Say when a construct is not supported yet

Type: task
Status: open
Blocked by: none (30 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/30-postgres-and-snowflake-state-themselves.md`)

## Goal

Valid SQL that a dialect is known not to read gets a message that says so, not a syntax error (D93).

## Slice

`SELECT a FROM t FOR UPDATE` with `--dialect postgres` prints:

```text
warning[chronicle::parse::not_supported_yet]: `FOR UPDATE` is not supported yet in the `postgres` dialect
 --> orders.sql:1:17
  |
1 | SELECT a FROM t FOR UPDATE
  |                 ^^^^^^^^^^
  = note: the rest of this statement was not checked; the SQL may be valid

checked 1 file(s): 0 error(s), 1 not supported yet, 0 unreadable
```

## Touches

- `chronicle-parser`: the list as part of `Syntax`, each entry with its first words or symbols (`Form`), its place (`UnsupportedPlace`) and an example; the list is asked only where an error is reported; an entry whose example does not give exactly its warning is refused when the dialect is built; the error kind; skipping to the end of the statement; the severity of the diagnostic
- `chronicle-authoring`: the builder method, and its `DialectError`
- `chronicle-dialects`: Postgres's list, from the causes of the 540 failing corpus cases (32 and 20 empty it); SQLite's and Snowflake's from their rows in roadmap.md, which then keep only what cannot be listed
- `chronicle-ast`, `chronicle-binder`: such a statement is `Statement::NotChecked`, with a reason of its own
- `chronicle-cli`: the count in the summary, where it is not 0; the exit code; `parse` prints the tree and the warning; `project` calls an unknown table "not checked" where such a statement may have defined it, until M22 records what it defines
- `chronicle-benchmark`: a case with one is rejected, and `corpus_report` counts such cases apart
- `chronicle-dialect-testing`: a suggested fix that lets the parser reach such a construct does not count as adding an error

## Done when

Tests first (conventions.md).

- the slice prints as above and exits 0; with a syntax error beside it in another statement, it exits 1 and both are shown
- a mistake before the construct is still an error; `SELECT a FROM t FOR` and `SELECT a FROM t FORM UPDATE` are syntax errors
- each listed construct is tested by kind and span
- an entry for a construct the dialect reads does not build, nor one whose example fails for something else; an inherited entry the dialect reads is dropped
- SQL that parses without an entry parses with it: `SELECT a ilike FROM t`
- `chronicle parse` prints the tree and the warning and exits 0; `chronicle project` reports no unknown table that a `CREATE TABLE` with such a construct may define
- no accepted-list changes; no statement on a list of what must stay rejected (D86) becomes accepted
- each of the 540 cases gets either a warning or a syntax error; the count of each is in the Answer

## Out of scope

- constructs that do not begin with words or a symbol of their own (a function call in `FROM`, a column list after an alias): they stay syntax errors until 20 or 32 reads them. The Answer lists them

## Docs

- design.md "The parser engine" and the recovery bullet of "CST"; D93; roadmap.md's table of differences and known gaps; README.md, where it shows what `check` prints

## Comments

- 24 December 2026: the user approved the plan and its nine rulings. They are written into the sections above; before, the ticket had an entry stand where hooks register, compared first words when the dialect is built, and removed both rows of roadmap.md. It lands in two parts: the mechanism with Postgres's row-locking clauses, then the lists of the three dialects.
