# M20-31 Say when a construct is not supported yet

Type: task
Status: resolved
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

## Answer

Built in two parts: the mechanism with Postgres's row-locking clauses, then the lists. Postgres lists 96 forms, SQLite 90, Snowflake 16, `ansi` none.

The lists needed more of the mechanism: a place can need a word in its node (`ON DELETE` after a constraint with `REFERENCES`) or need the node to end in another (`JOIN` after an `UPDATE` that ends in a table); after a last word `AS` or a last operator, what follows must fit; and an entry can have a name for messages ("`JOIN` in an `UPDATE`"), where the dialect reads its first words elsewhere.

New symbols: Postgres `@>` `<@` `~` `~*` `!~` `!~*` `->>` `#>>`; SQLite `==` `<<` `>>` `~`. New words, each still a name anywhere: Postgres `TIMESTAMPTZ`; SQLite `ROWID`, `STRICT`; Snowflake `NAME`. Postgres's operators `&&`, `~~`, `@@`, `#>`, `?`, `|` and `<<` are not listed and stay syntax errors.

Of the 540 frozen Postgres cases that fail, 501 get only the warning and 39 a syntax error: a function call in `FROM` 32, `OFFSET` with an expression or without `ROW` 4, `t.*` as an argument 2, columns after a table's alias 1. Of the upstream cases, 15 of Postgres's 207 get only the warning and none of Snowflake's 278; SQLite has none.

What cannot be listed, because it begins with nothing of its own, stays a syntax error. Postgres: a function call in `FROM` and `WITH ORDINALITY`, columns after a table's alias, `OFFSET` before `LIMIT`, without `ROW` or with an expression, `t.*` as an argument, a field of a row (`(a).b`). SQLite: its row in roadmap.md; `ESCAPE` after `GLOB` is there because an entry would excuse `a = b ESCAPE 'x'`. Snowflake: more than one pattern in `LIKE ANY`, `''` and `$$$$` in a `FETCH`, an interval's precision, and a second column in `ALTER TABLE .. ALTER`.

One test changed, by the user's ruling: M20-30's `a_unit_an_interval_does_not_have_is_no_label` had a plural after an interval's string (`INTERVAL '3' DAYS`) as an error, which Snowflake's page allows. The six plurals are listed; `WEEK` and `QUARTER` stay errors there.

Mistakes that still get the warning, because first words alone cannot tell them apart: a missing table name (`ALTER TABLE OWNER TO u`), nothing after an operator (`a ^ FROM t`), and a clause that stands where another form of the statement has it (`CREATE TEMP TABLE t AS SELECT 1 ON COMMIT DROP`; in SQLite, `CHECK (a) ON CONFLICT IGNORE` on a column).

## Comments

- 24 December 2026: the user approved the plan and its nine rulings. They are written into the sections above; before, the ticket had an entry stand where hooks register, compared first words when the dialect is built, and removed both rows of roadmap.md. It lands in two parts: the mechanism with Postgres's row-locking clauses, then the lists of the three dialects.
