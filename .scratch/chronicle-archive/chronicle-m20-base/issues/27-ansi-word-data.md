# M20-27 ANSI's word data

Type: task
Status: resolved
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

## Answer

Built on 22 December 2026.

**What was built**

- **`ansi`'s words are its own.** The 257 non-reserved words of SQL:2023, taken from ISO's published grammar, are `NON_RESERVED` in `chronicle-dialects/src/ansi/non_reserved.rs`, a plain Rust array. `data/non_reserved.txt`, `keywords::NON_RESERVED` and their half of `chronicle-language/build.rs` are deleted. `Keyword` and `keywords.txt` stay in `chronicle-language`; the grammar confirms its 376 words.
- **73 words are dropped from the list**, recorded in `research-q2-sql-clause-5.md` (5.4). A hook needs only `LIMIT` of them, so 72 are no longer declared.
- **Words outside the standard.** `OUTSIDE_THE_STANDARD` in `ansi::words` holds 12, each with its form: `DATETIME`, `IF`, `INDEX`, `LIMIT`, `MATERIALIZED`, `QUARTER`, `RENAME`, `REPLACE`, `STRUCT`, `TARGET`, `TEMP`, `WEEK`.
- **An undeclared hook word does not compile.** `ansi`'s `word!` macro checks the two lists while the program compiles, so the rule covers every hook, also one added later.
- **`LIMIT` and `RETURNING` can be names in `ansi`.** Both clauses stay. The table a `DELETE` changes does not take `RETURNING` as an alias without `AS`, so `DELETE FROM t RETURNING a` still parses; in an `UPDATE` it does, because only `SET` may follow. `LIMIT` after a changed table is its alias, since `ansi` has no such clause there: `DELETE FROM t LIMIT` parses, and `DELETE FROM t LIMIT 5` is an error at the `5`, not at `LIMIT`.
- **Other dialects.** Postgres and SQLite reserve both words. Snowflake keeps `LIMIT` from being a bare name (its class stays non-reserved), so `SELECT * FROM tbl, LIMIT` stays an error.

**Rulings (22 December 2026)**

1. `RETURNING` becomes a name in `ansi` now, though its clause stays until 03. Where a bare alias may stand it is then the alias, and what follows it is the error: `INSERT INTO t SELECT a FROM u RETURNING a`, `UPDATE t SET a = 1 FROM v RETURNING a`, `DELETE FROM t USING v RETURNING a`, and also `INSERT INTO t SELECT a RETURNING a`. Postgres and SQLite still parse all four. Tests pin both.
2. Snowflake does not reserve `RETURNING`, so it behaves like `ansi` there.

**For 03.** Only `RETURNING`'s clause leaves `ansi`: the word is a non-reserved word of SQL:2023 and stays. `LIMIT` leaves with its clause and its word. Snowflake registers `LIMIT` and not `RETURNING`.

**Notes**

- A dialect that extends `ansi` and begins a form with one of the 72 words must now declare it, or its build fails with `UndeclaredWord`. No built-in dialect does.
- Where Postgres and SQLite report or skip a misplaced `LIMIT` or `RETURNING`, the word is now a keyword and not a name, because it is reserved. Error codes and spans are the same.
- `BOOL`, `TEXT`, `BYTEA` and `UUID` are type spellings, not hook words, and stay undeclared.
