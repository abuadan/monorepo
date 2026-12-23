# M20-30 Postgres and Snowflake state themselves

Type: task
Status: open
Blocked by: chronicle-m20-base/28

## Goal

Postgres and Snowflake have exactly what they list (D74), and SQL that Postgres rejects is found and kept out (D86).

On 23 December 2026 `postgres` accepted `SELECT * FROM a JOIN b`, `DELETE FROM user` and `CREATE TABLE t (a, b int)`. Against Postgres 17's grammar it accepted 726 of 30,404 mixed statements wrongly and 355 of 46,879 statements with one typo, and grouped 4,707 of about 84,000 expressions differently. A prototype that lists its constructs had 92, 30 and 0, and lost no corpus case.

## Slice

Each of the two starts from the common lexical set (D91) and registers its constructs one by one: `ansi`'s hooks where the database has every form, its own where it does not.

## Touches

Part 1, Postgres:

- words from Postgres's published keyword list, each with the places where it may be a name (D73, D82); its own operator levels, set operators, literal words and types, so that a type of the shared catalog it lacks (`BLOB`) is not one of its own
- its constructs, listed; hooks of its own where `ansi`'s accept a form Postgres lacks: at least `JOIN` (needs `ON` or `USING`), `CREATE TABLE` (a column needs a type) and `IN`
- the two lists of D86, with a test that reads them, for Postgres and SQLite; the check against each database becomes a tool in the repository that no test or build runs
- a dialect that lists its hooks and registers its own `FETCH` keeps it after a bracketed query: today `ansi::Query` asks for `ansi::Fetch` by type, and the clause is lost silently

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

- new Postgres syntax (20); lowering (07, 21); making the parsing functions public (03)
- telling "not supported yet" from "wrong" in a message (roadmap.md, Q5)

## Docs

- design.md "Where the code is today" and "Where dialects live"; roadmap.md's table of differences and known gaps
