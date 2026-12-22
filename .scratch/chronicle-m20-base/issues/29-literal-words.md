# M20-29 `NULL`, `TRUE` and `CURRENT_DATE` are not columns

Type: task
Status: open
Blocked by: none (12 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/12-ansi-as-a-dialect.md`)

## Goal

A word that is a value lowers as that value, not as a column of that name. Split from 12 on 22 December 2026. It must land before M22 binds columns.

## Slice

Today `NULL` and `null` are unequal after lowering, and a visitor that renames columns renames `NULL`. `ansi` declares a table of literal words, each with a typed meaning; the parser gives each meaning a core node kind, and lowering reads the kind, never the text (D73, D90).

## Touches

- a dialect table of literal words with a typed meaning: null, true, false, a function written without brackets (`CURRENT_DATE`, `CURRENT_TIMESTAMP`, ...). It is data in the `Syntax`, inherited through `.extends`, and each word must be declared
- core node kinds for the meanings, with views, contracts (`contract` in `chronicle-dialect-testing`) and AST values. A literal word followed by `.` or `(` stays a name or a call
- `USER` and `VALUE` stay columns: D82 lets them be names
- `NULL` where the grammar already reads it as a keyword (`IS NULL`, `NOT NULL`, `DEFAULT NULL`) is unchanged

## Done when

Tests first (conventions.md).

- `SELECT NULL` and `SELECT null` are equal, and neither they nor `TRUE` and `CURRENT_DATE` lower to a column
- a visitor that renames every column leaves them alone
- a dialect that declares no such table reads `TRUE` as a column
- the tree snapshots that contain one of these words change, and only those: each is shown to the user before it is edited. Accepted-lists are unchanged

## Out of scope

- the types of the values (M23)

## Docs

- design.md's table of dialect parts; the row about `NULL` in roadmap.md's table of differences
