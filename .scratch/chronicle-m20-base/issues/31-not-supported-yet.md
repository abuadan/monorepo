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

- `chronicle-parser`: the list as part of `Syntax`, by place and first words, the form hooks begin with (`FirstWords`); an entry that begins as a registered construct does is refused when the dialect is built; the error kind; skipping to the end of the statement; the severity of the diagnostic
- `chronicle-authoring`: the builder method, and its `DialectError`
- `chronicle-dialects`: Postgres's list, from the causes of the 540 failing corpus cases (32 and 20 empty it); SQLite's and Snowflake's from their rows in roadmap.md, which then go
- `chronicle-cli`: the count in the summary; the exit code
- `chronicle-benchmark`: a case with one is rejected, and `corpus_report` counts such cases apart

## Done when

Tests first (conventions.md).

- the slice prints as above and exits 0; with a syntax error beside it in another statement, it exits 1 and both are shown
- a mistake before the construct is still an error; `SELECT a FROM t FOR` and `SELECT a FROM t FORM UPDATE` are syntax errors
- each listed construct is tested by kind and span
- an entry for a construct the dialect reads does not build
- no accepted-list changes; no statement on a list of what must stay rejected (D86) becomes accepted
- each of the 540 cases gets either a warning or a syntax error; the count of each is in the Answer

## Out of scope

- constructs that do not begin with words or a symbol of their own (a function call in `FROM`, a column list after an alias): they stay syntax errors until 20 or 32 reads them. The Answer lists them

## Docs

- design.md "The parser engine" and the diagnostics section; roadmap.md's table of differences and known gaps; README.md, where it shows what `check` prints
