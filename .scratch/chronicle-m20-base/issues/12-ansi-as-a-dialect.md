# M20-12 ANSI as a dialect

Type: task
Status: open
Blocked by: chronicle-m20-base/11, chronicle-m20-base/08

## Goal

ANSI is a dialect like any other, built in `chronicle-dialects` with the authoring API (D43, D90; design.md requirement 3), and the parser engine holds no SQL words.

## Slice

`ansi::dialect()` is built from ANSI hooks and tables in `chronicle-dialects/src/ansi/`; the parser crate contains no SQL keyword outside its tests.

## Touches

- the parser's skeleton (`grammar/{statement,query,select,from,expr,name}.rs`: the statement list, `WITH` and set operations, `SELECT` and its list, `FROM`, expression primaries) and `spec.rs`'s core rules (`core_forms`, `core_joins`, `core_statements`, `CoreClause::grammar`) become ANSI hooks and tables
- ANSI's words, its structural reserved list (D82) and `;` as its statement terminator are ANSI's language data and syntax
- the parser's ANSI tests move to `chronicle-dialects/tests/`, beside ANSI's fixture; the parser keeps engine tests with test hooks
- Postgres, Snowflake and SQLite extend ANSI's hooks; their own remaining rules stay interpreted until 03

## Done when

Tests first (conventions.md).

- ANSI's fixture, the conformance harness and every corpus accepted-list (08) are unchanged
- no `Keyword` variant is named in `chronicle-parser`'s non-test code
- a dialect built with no `.extends` parses no query (each statement is an unknown-statement error); the same dialect with `.extends(ansi::dialect())` parses it (moved here from 10, where ANSI's query grammar was still in the parser)
- the parser's tests run with test hooks only; ANSI's grammar tests run from `chronicle-dialects/tests/`

## Out of scope

- gating `::` and `$`, removing inherited forms and deleting the interpreter (03)

## Docs

- design.md "Where dialects live" and "Where the code is today"; `chronicle-parser/README.md`
