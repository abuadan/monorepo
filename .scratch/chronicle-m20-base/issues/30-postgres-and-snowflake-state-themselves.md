# M20-30 Postgres and Snowflake state themselves

Type: task
Status: open
Blocked by: none (28 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/28-sqlite-stands-alone.md`)

## Goal

Postgres and Snowflake have exactly what they list (D74), and SQL that Postgres rejects is found and kept out (D86).

On 23 December 2026 `postgres` accepted `SELECT * FROM a JOIN b`, `DELETE FROM user` and `CREATE TABLE t (a, b int)`. Against Postgres 17's grammar it accepted 726 of 30,404 mixed statements wrongly and 355 of 46,879 statements with one typo, and grouped 4,707 of about 84,000 expressions differently. A prototype that lists its constructs had 92, 30 and 0, and lost no corpus case.

## Slice

Each of the two starts from the common lexical set (D91) and registers its constructs one by one: `ansi`'s hooks where the database has every form, its own where it does not.

## Touches

Part 1, Postgres:

- words from Postgres's published keyword list, each with the places where it may be a name (D73, D82). `NamePlaces` states the four classes of Postgres's keywords, and three places are missing from `NamePosition`: an alias without `AS`, now decided by the keyword's class (`SELECT 1 year` is an error, `SELECT 1 left` is valid), a label (`t.select`, `SELECT 1 AS select`) and a parameter name (`CREATE FUNCTION f(left int)`). Also its own operator levels, set operators, literal words and types, so that a type of the shared catalog it lacks (`BLOB`) is not one of its own
- its constructs, listed; hooks of its own where `ansi`'s accept a form Postgres lacks: at least `JOIN` (needs `ON` or `USING`), `CREATE TABLE` (a column needs a type) and `IN`
- the two lists of D86, with a test that reads them, for Postgres and SQLite; the check against each database becomes a tool in the repository that no test or build runs
- a dialect that lists its hooks and registers its own `FETCH` keeps it after a bracketed query: today `ansi::Query` asks for `ansi::Fetch` by type, and the clause is lost silently

- what 28 left for a dialect to state: `NameDepth`, where `NameRules::most_parts` gives a setting a table's depth and a schema one less, which fits SQLite alone (`SET a.b.c.d = 1` is valid in Postgres, and `DROP SCHEMA a.b` is not); `TypeNames`, `TypeArguments`, `HexStrings`. The doc comments that say "state theirs in M20-30" go
- `SET x = 1` and `SET x FROM CURRENT` look ahead for a setting and then read a table's name (`settings.rs`, `routines.rs`): both read a setting, which changes a message
- `VARCHAR(-5)` is reported as a size that is not a whole number; it is one, below zero

Part 2, Snowflake:

- the same from its documentation, each choice the documentation does not settle marked; documented as not verified (D74)

## Done when

Tests first (conventions.md).

- neither dialect extends `ansi`; the hooks of each are listed by name in a test
- the three statements above are errors in `postgres`, tested by kind and span
- grouping agrees with Postgres's grammar on the generated expressions; every statement still accepted wrongly is on its list with a ticket
- no accepted-list loses an entry; the corpora and the conformance harness are otherwise unchanged; no parse benchmark is over 10% slower
- no test or build runs a database

## Out of scope

- new Postgres syntax (20, 32); lowering (07, 21); making the parsing functions public (03)
- telling "not supported yet" from "wrong" in a message (31, D93)

## Docs

- design.md "Where the code is today" and "Where dialects live"; roadmap.md's table of differences and known gaps

## Answer

Part 1, Postgres, built 23 December 2026. Part 2, Snowflake, is open: it extends `ansi` as before.

- **`postgres` extends nothing.** It lists its words, operator levels, types and hooks: `ansi`'s hooks where Postgres has every form, its own elsewhere. A test names them all. The reference is the grammar of Postgres 19.
- **Words** are the 499 keywords of `kwlist.h` in their four classes, each with the places where it names something. `NamePosition` has three new places (`BareAlias`, `Label`, `Parameter`), and a dialect states with `OptionalNames` whether an alias without `AS` follows the keyword's class or its places.
- **What 28 left:** `NameDepth::UnqualifiedSchema` (`DROP SCHEMA a.b` is an error and a table's parts are not counted); a setting is read as one; a size below zero has a message of its own; a dialect's own `FETCH` stays after a bracketed query. `ParserApi::clause_of` finds a clause by its node kind and replaces `ParserApi::clause::<H>`, which is deleted: asking by hook type is what lost the `FETCH`.
- **A hook is ruled out by its first letter and length** before its first words are compared with the next token, so the longer list of hooks does not slow the parse.
- **The lists of D86** are `chronicle-dialects/tests/lists/`, read by `tests/lists.rs`. The checks against each database are `chronicle-dialects/checks/`, which no test or build runs.

Against Postgres 19's grammar:

| | Before | After |
|---|---|---|
| mixed statements accepted wrongly | 726 | 20 |
| statements made from SQLite's grammar | 505 | 8 |
| statements with one typo | 355 | 1 |
| expressions grouped differently | 4,707 | 0 |

The frozen corpus is unchanged at 1,405 of 1,945. Of the upstream corpus `postgres_1493` and `postgres_1550` are now rejected, as Postgres does (`COPY .. column`: the word is reserved), and `postgres_5866` (`CREATE TABLE t (i INTERVAL)`) is accepted. The user approved the two as the one exception to "no accepted-list loses an entry".

Not read any more, though the grammar has it: `a ISNULL` and `a NOTNULL` (they were read as an alias), `ONLY` before a table in `FROM`, `DELETE` and `UPDATE` (it was read as the table) and `FROM current_date` and its like. Each needs new syntax, which is 32's.

What is still accepted wrongly is on the list under 20, 32 or M23. `SELECT 1 FROM user` is valid but was read by accident, as a table; the hook `UserTable` keeps it until 32 reads functions in a `FROM`.
