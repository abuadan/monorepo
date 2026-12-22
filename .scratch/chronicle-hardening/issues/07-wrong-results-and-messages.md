# Hardening-07 Wrong type sizes and unclear errors

Type: task
Status: open
Blocked by: none

## Goal

A type's size is read as written or reported, and an error names what is missing (R8, R9).

## Touches

- `logical` and `sizes` (`chronicle-views/src/data_type.rs`), reproduced: `NUMERIC(1_0,2)` reads as precision 2 with no scale (SQLite's `0x10` too), sizes too large are dropped, a missing array element becomes `"UNKNOWN"`. Read numbers by token shape, keep their position, return a typed error
- reproduced: `DECIMAL(1,2,3,4)` and `VARCHAR('q')` pass with no message. Check the number and kind of arguments per type. The per-type size rule is M23's (roadmap.md, "Known gaps": `INTEGER(10K)`); do here only what needs no type declarations
- reproduced: `SELECT a. FROM t` says "expected `;` or end of input". `parse_path` and `parse_defined_path` (`chronicle-parser/src/grammar/name.rs`) say "expected a name after `.`"
- reproduced: `DROP SCHEMA` asks for a "table name"; window, constraint and `RENAME TO` names are called columns (`chronicle-dialects/src/ansi/{schema_statements,window,data_statements}.rs`). Add `Schema`, `Index`, `Window` and `Constraint` name positions, and use `Alias`
- `expected_any(p, &[])` (`ansi/expressions.rs`) says only "a valid alternative". Pass the real ones
- `alternatives` (`grammar/engine.rs`) runs `dedup` on an unsorted list, so an alternative can repeat. An ordered set
- `PostfixExpr` and `TernaryExpr` (`chronicle-views/src/lib.rs`) expose no operator. Add accessors

## Parts

1. Type sizes
2. Messages and name positions
3. View accessors

## Done when

Tests first (conventions.md), by kind and span (R11).

## Out of scope

- Postgres rejecting `NUMERIC(1000,-2)`, and Snowflake's `NUMBER(38,0)` having no logical type: both reproduced, both need M23's open types (D4). Listed in 21
