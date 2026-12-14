# chronicle-parser

The Chronicle grammar: tokens in, a lossless Rowan CST out, with every error it found. For what Chronicle is and where it is going, see the [Chronicle README](../chronicle/README.md); for how the layers fit, see [design.md](../chronicle/design.md).

## Pipeline

`Scanner` (extents) → `Lexer` (token kinds), both in `chronicle-lexer` ([LEXING.md](../chronicle-lexer/LEXING.md)) → `Input` (dialect classification: keyword or identifier, glued forms, `SyntaxKind`) → grammar, which emits `Event`s → `build_tree` places whitespace and comments and builds the green tree. `Event`, `Input` and `build_tree` are crate-private.

Concatenating every token in the tree reproduces the source exactly, including for input with errors.

## Public API

- `parse(source, &dialect) -> Parse`: the one entry point. It always returns a tree, plus `errors()`; an editor uses that directly, and a batch tool calls `.into_result()` to get the tree or every error found.
- `Parse`: the immutable green tree and its dialect (`Send + Sync`). `syntax()` gives a navigable tree; `kind_name()` names dialect-private kinds; `into_result()` turns it into `Result`.
- `ParseError` / `ParseErrors`: typed errors with exact spans (conventions R8, R9). `ParseError::to_diagnostic(source)` converts to the one diagnostic model in `chronicle-diagnostics`, which also renders it. The `chronicle` facade has `render_parse_errors` and `render_short`.
- The dialect types are re-exported from `chronicle-dialect`.

Nothing else is public: the event stream and the tree builder are internal ([roadmap.md](../chronicle/roadmap.md#m5-simplify), M5-02).

## Glossary

- **Trivia**: whitespace and comments. The tree keeps them, the grammar never sees them.
- **Event**: one step of the flat stream the grammar emits: `Start(kind)`, `Token { kind }` (consume the next significant token) or `Finish`. Events carry no text and no spans. They exist so that trivia is placed by one rule in one place (`build_tree`), not by every grammar rule.
- **Input**: the dialect-classified tokens, trivia included, that events refer to.
- **Green tree**: Rowan's immutable, shareable tree (`GreenNode`). `build_tree` replays events into one.
- **Parse**: a green tree, its errors and its dialect. `syntax()` makes a navigable red tree from it.

## What parses today

- Queries: `SELECT`, CTEs (`WITH`, `RECURSIVE`, `[NOT] MATERIALIZED`), set operations with precedence, subqueries, joins, windows.
- Expressions through a Pratt parser that reads the dialect's operator table, including `INTERVAL`, typed literals, `ARRAY[...]` and `STRUCT(...)`.
- DML: `INSERT`, `UPDATE`, `DELETE`, `MERGE`. DDL: `CREATE`, `ALTER`, `DROP`.
- Multi-statement files.
- Clauses, statements and expression forms a dialect declares, plus registered extensions.

The built-in dialects (`standard`, the ANSI SQL baseline; `snowflake`, a wiring example rather than full Snowflake, and `sqlite`) live in `chronicle-dialects`; parser tests build their own small dialects. None of this is a claim of SQL-standard conformance.

## Recovery

The parser never gives up. After an error it resynchronises at statement, clause and list boundaries, so later independent errors are still reported. Bad input is kept in `Error` nodes, and a token with a lexical error stays in the tree, so no source byte is lost.

## Layout

Grammar is organised by production family in `src/grammar/` (`statement.rs`, `query.rs`, `select.rs`, `from.rs`, `expr.rs`, `name.rs`, and `engine.rs` for dialect-declared syntax). Errors are in `src/error/`.
