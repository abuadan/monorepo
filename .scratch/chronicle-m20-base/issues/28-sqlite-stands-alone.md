# M20-28 SQLite stands alone, and `FETCH FIRST`

Type: task
Status: open
Blocked by: none (27 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/27-ansi-word-data.md`)

## Goal

SQLite has exactly the constructs it lists (D74), so a construct `ansi` gains never reaches it. Split from 12 on 22 December 2026.

## Slice

`sqlite::dialect()` starts from the common lexical set, declares its own words, and registers ANSI's public hook types one by one. `ansi` gains `FETCH FIRST`, which SQLite does not register and rejects.

## Touches

- SQLite's words come from SQLite's published keyword list; its operators, set operators, name rules, type spellings, literal words (the six it keeps of `ansi`'s, M20-29) and separator are stated in `sqlite.rs`, not inherited. The `SCAFFOLD(M20-28)` marker there goes
- the ANSI constructs SQLite has are registered as hooks (`.query(ansi::Query)`, `.query_term(ansi::Select)`, `.statement(ansi::Create)`, ...), its clauses with `.clause::<ansi::Select>(..)`
- a `SELECT` clause `OFFSET .. ROWS FETCH FIRST .. ROWS ONLY` in `ansi`, a hook like the others, with its views, its contract and its place in lowering (a field of the AST, or counted as not checked)
- what SQLite then rejects that it accepts today is intended (D74): `EXTRACT(.. FROM ..)`, `INTERVAL '1' DAY`, `ARRAY[..]`, `STRUCT(..)`, `MERGE`, `x::type`, typed literals and whatever else the list turns up. Each is checked against SQLite's documentation and listed in the Answer with a test

## Done when

Tests first (conventions.md).

- `SELECT a FROM t FETCH FIRST 1 ROWS ONLY` parses with `ansi` and is an error with `sqlite`
- each construct in the Answer's list is an error with `sqlite`, tested one by one
- a hook added to `ansi` does not reach SQLite: SQLite's hooks are listed by name in a test
- SQLite's fixture, the conformance harness and every corpus accepted-list are unchanged
- no `SCAFFOLD(M20-28)` marker is left

## Out of scope

- removing `LIMIT` and `RETURNING` from `ansi` (03)

## Docs

- design.md "Where the code is today"; the row about SQLite in roadmap.md's table of differences
