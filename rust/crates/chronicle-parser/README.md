# chronicle-parser

The Chronicle grammar: tokens in, a lossless Rowan CST out, with every error it found. For what Chronicle is and where it is going, see the [Chronicle README](../chronicle/README.md); for how the layers fit, see [design.md](../chronicle/design.md).

## Pipeline

`Scanner` (extents) → `Lexer` (token kinds), both in `chronicle-lexer` ([LEXING.md](../chronicle-lexer/LEXING.md)) → `Input` (dialect classification: keyword or identifier, glued forms, `SyntaxKind`) → grammar, which emits `Event`s → `build_tree` places whitespace and comments and builds the green tree.

Concatenating every token in the tree reproduces the source exactly, including for input with errors.

## Public API

- `parse(source, &dialect) -> Result<Parse, ParseErrors>`: the tree, or every error found.
- `parse_with_recovery(source, &dialect) -> Parse`: always a tree, plus `errors()`. This is what an editor uses.
- `Parse`: the immutable green tree and its dialect (`Send + Sync`). `syntax()` gives a navigable tree; `kind_name()` names dialect-private kinds; `into_result()` turns it into `Result`.
- `ParseError` / `ParseErrors`: typed errors with exact spans (conventions R8, R9). `ParseError::to_diagnostic(source)` converts to the one diagnostic model in `chronicle-diagnostics`, which also renders it. The `chronicle` facade has `render_parse_errors` and `render_short`.
- The dialect types are re-exported from `chronicle-dialect`.

`parse_events*`, `TreeSink` and `RowanSink` are also public today; M5 makes `parse` the one entry point and removes `TreeSink` ([roadmap.md](../chronicle/roadmap.md#m5-simplify)).

## What parses today

- Queries: `SELECT`, CTEs (`WITH`, `RECURSIVE`, `[NOT] MATERIALIZED`), set operations with precedence, subqueries, joins, windows.
- Expressions through a Pratt parser that reads the dialect's operator table, including `INTERVAL`, typed literals, `ARRAY[...]` and `STRUCT(...)`.
- DML: `INSERT`, `UPDATE`, `DELETE`, `MERGE`. DDL: `CREATE`, `ALTER`, `DROP`.
- Multi-statement files.
- Clauses, statements and expression forms a dialect declares, plus registered extensions.

Dialects today are `standard` and `snowflake-poc` (a wiring example, not full Snowflake). None of this is a claim of SQL-standard conformance.

## Recovery

The parser never gives up. After an error it resynchronises at statement, clause and list boundaries, so later independent errors are still reported. Bad input is kept in `Error` nodes, and a token with a lexical error stays in the tree, so no source byte is lost.

## Layout

Grammar is organised by production family in `src/grammar/` (`statement.rs`, `query.rs`, `select.rs`, `from.rs`, `expr.rs`, `name.rs`, and `engine.rs` for dialect-declared syntax). Errors are in `src/error/`.
