# Hardening-07 Wrong type sizes and unclear errors

Type: task
Status: resolved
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

## Answer

**Part 1, type sizes.** Both findings were real.

- `DataType::logical` returns `Result<_, DataTypeError>`, with a kind and a span: `SizeNotWhole`, `SizeTooLarge`, `TooManySizes`, `MissingElementType` (`ARRAY`) and `MissingFields` (`STRUCT`, which became a struct with no fields). A size is read by `whole_number` in `chronicle-lexer`, which uses the lexer's own number scan, so `1_0`, `0x10`, `0o2` and `0b1010` have their values. `chronicle-views` now depends on `chronicle-lexer`.
- The parser takes one or two numbers after a type the dialect's catalog names, whichever type it is; `VARCHAR('q')`, `VARCHAR(?)` and `DECIMAL(1,2,3,4)` are errors. A type the dialect does not know still takes any literals (`geometry('POINT', 4326)`).
- `VARCHAR(10, 2)` and `NUMERIC(1.5)` still parse. SQLite allows two sizes for any type, so a lower limit needs the type declarations of M23. `logical` reports both, but only tests call it today (roadmap.md, "Known gaps").
- Found on the way: `logical` overflowed the stack on a deeply nested type. It now goes through `with_room`, and `tests/nesting.rs` covers `ARRAY<..>` and `STRUCT<..>`.
- Left: `Display`, `Clone`, `==`, `Hash` and `Debug` of `chronicle_types::DataType` recurse without room. Unoptimised, on a 2 MB stack, they overflow at about 5,000 nested structs (`Display` for arrays too); freeing the type does not. No command reaches them. M23 rewrites that type (roadmap.md, "Known gaps").

**Part 2, messages and name positions.** All five findings were real. The ticket was wrong on one point: `NamePosition` already had `Schema`, so only `Index`, `Window` and `Constraint` are new, and `DROP SCHEMA` uses the one that was there.

- A path that ends in a dot says "expected a name after `.`" (`Expectation::NameAfterDot`), at the token found there or at the end of input. A reserved word directly after the dot (`a.from`) was meant as the name, so it still says to quote it. The dot of `t.*` stays with the select item.
- `DROP SCHEMA` and `DROP INDEX`, `CONSTRAINT`, `WINDOW` and `OVER`, `RENAME TO`, and the aliases of `UPDATE`, `DELETE` and `MERGE` name what is missing.
- `= ANY ()` says "a query or an expression". Other errors left a choice out: a frame bound, `SET a =` and `VALUES ()` listed only words, `OVER` only `(`, a table element only constraints, and `RENAME` only `TO` and `COLUMN`. They use the new `Expectation::Either`: "an expression or `DEFAULT`".
- `alternatives` lists each first terminal once, in the order written.
- Postgres: `COMMENT ON` and `GRANT` call each kind of object by its own name, not a table (user's decision, 23 December 2026). The words of a kind are a table's name only before `,`, `.`, `TO` or `FROM`, so `GRANT ALL ON SEQUENCE 1 TO r` says "a sequence name" and `GRANT SELECT ON schema TO r` still parses.
- Left: `ansi`'s `CREATE VIEW` and `DROP VIEW` still say "a table name", since a view has no position.

**Part 3, view accessors.** The finding was real. `PostfixExpr::operator` gives the whole operator (`IS NOT NULL`) and `TernaryExpr::operators` both of them, in order (`NOT BETWEEN` and `AND`). They return what `BinaryExpr::operators` returns, whose type is now `WrittenOperator` instead of `InfixOperator`, since a postfix operator is not infix.

- Left: `PrefixExpr::operator` returns one token, so a prefix operator a dialect declares with several words gives only its first. No built-in dialect has one.
