# M20-30 Postgres and Snowflake state themselves

Type: task
Status: resolved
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

### Part 1, Postgres (23 December 2026)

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

### Part 2, Snowflake (24 December 2026)

- **`snowflake` extends no other dialect.** It starts from its own lexing and lists its words, operator levels, set operators, types and 31 hooks: 12 of `ansi`'s and 19 of its own (`chronicle-dialects/src/snowflake/`). A test names them all. `QUALIFY` and `@stage` still go through the `Rule` interpreter, which can only place a clause beside one that is there already, so the dialect is built in two steps (`hooks`, then `build`) until M20-03 ports them.
- **The reference is Snowflake's documentation, and nothing has checked the dialect against a database (D74).** Each construct names its page. A form a page shows is accepted if it parsed before; one a page excludes, or that is on no page, is rejected; what the pages leave open is marked "not verified". Four forms are kept though no page has them (user's rulings, 24 December 2026): `IS TRUE`, `IS FALSE` and `IS UNKNOWN`; an alias of the table an `UPDATE` or `DELETE` changes; `NULL` as a column constraint; and the type `CHARACTER VARYING`.
- **Words** are those of "Reserved & limited keywords", with the places its restrictions name. Three of its restrictions have no place: a name in a `SHOW`, a word that is a table's name but not in a `FROM`, and `CONSTRAINT`, which is no column in `CREATE TABLE` alone.
- **`RETURNING` is gone, `LIMIT` stays** (ruling of 22 December 2026).
- **The lists of D86** are `tests/lists/snowflake_rejected.sql` and `snowflake_accepted_wrongly.sql`; the second has four statements, all M23's.

`ansi`, `postgres` and `sqlite` have the same trees and errors as before on 329,373 inputs. The corpus is unchanged: Snowflake 29 of 278 upstream, 122 of 615 in all, and 1,405 of 1,945 of the frozen corpus.

Rejected now, among others: `SIMILAR TO`, `BLOB`, `STRUCT(..)`, `ARRAY[..]`, `OVERLAY`, `TRIM(BOTH ..)`, a `WINDOW` clause, `MATERIALIZED`, `EXCEPT ALL`, `INTERVAL '1' WEEK` (the unit belongs in the string), and a table's column without a type. Some of these are "not verified": no page has them, and a worksheet may still take them.

Not solved, and both parsed before: `POSITION(x IN y)` is an error where `x` has 128 tokens or more, and `a LIKE ANY (..) ESCAPE '!'` where the brackets hold 256 or more. With an `ESCAPE` the node is of another kind, and a hook gives the kind before it reads what the node holds. It needs a change in `chronicle-parser`; it is in the roadmap's gaps.
