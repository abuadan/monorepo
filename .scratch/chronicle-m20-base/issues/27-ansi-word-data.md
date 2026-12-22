# M20-27 ANSI's word data

Type: task
Status: open
Blocked by: chronicle-m20-base/12

## Goal

The words `ansi` declares are its own data, and only those the standard has (D82). Split from 12 on 22 December 2026.

## Slice

`ansi` builds its `Words` from a list in `chronicle-dialects/src/ansi/`; `chronicle-language` holds the vocabulary (`Keyword`) and no list of any dialect's.

## Touches

- `data/non_reserved.txt` and the `keywords::NON_RESERVED` its `build.rs` generates move to `chronicle-dialects/src/ansi/`, with the choices of which words ANSI reserves. `Keyword` and `keywords.txt` stay in `chronicle-language`: `Word` holds a `Keyword` below the parser, and D90 puts the SQL vocabulary there
- the 73 words of `non_reserved.txt` that are not in SQL:2023 are dropped. `research-q2-sql-clause-5.md` (§5) counts them without listing them: recompute them from ISO's published grammar (its ISO-BNF23 source, a download) and record the list in that file
- `ansi::words`'s `OUTSIDE_THE_STANDARD` becomes every word `ansi`'s own hooks need although the standard's lists lack it, each with the clause or form that needs it. Today it has only the four that hooks begin with; `IF`, `MATERIALIZED`, `QUARTER`, `RENAME`, `REPLACE`, `TARGET` and `WEEK` are read but not declared, which the builder does not notice. It also gains those of the 73 a construct uses, and shrinks as 03 gates the leaks
- `LIMIT` and `RETURNING` leave `ansi`'s structural list (`NAME_RESERVED`), so they can be names in `ansi`, and Postgres, Snowflake and SQLite reserve what they need. Both stay declared, with their clauses, in `ansi` until 03 removes the leak: an ANSI corpus case and six accepted Snowflake cases use `LIMIT`

## Done when

Tests first (conventions.md).

- no list of ANSI's words is outside `chronicle-dialects/src/ansi/`, except the vocabulary
- `SELECT limit FROM t` parses with `ansi`, and `SELECT a FROM t LIMIT 1` still does
- every word an ANSI hook reads is declared by `ansi`, tested over all of them
- a word dropped from the list is not declared by `ansi` (tested by name for a few), and the full list of dropped words is recorded
- fixtures, the conformance harness and every corpus accepted-list are unchanged

## Out of scope

- SQLite's own words (28); removing `LIMIT` and `RETURNING` from `ansi` (03)

## Docs

- `KEYWORDS.md` (both lists: where they are and what they are for); design.md "Where the code is today"
