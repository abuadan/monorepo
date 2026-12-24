# chronicle-parser

The Chronicle grammar: tokens in, a lossless Rowan CST out, with every error it found. For what Chronicle is and where it is going, see the [Chronicle README](../chronicle/README.md); for how the layers fit, see [design.md](../chronicle/design.md).

## Pipeline

`Scanner` (extents) → `Lexer` (token kinds), both in `chronicle-lexer` ([LEXING.md](../chronicle-lexer/LEXING.md)) → `Input` (the significant tokens and the dialect's facts about them, such as whether a word is reserved; it gives punctuation and literals their `SyntaxKind` but never a word, whose kind, keyword or name, the grammar chooses where it consumes it (D91); it glues and reclassifies nothing) → grammar, which emits `Event`s → `build_tree` places whitespace and comments and builds the green tree. `Event`, `Input` and `build_tree` are crate-private.

Concatenating every token in the tree reproduces the source exactly, including for input with errors.

## Public API

- `parse(source, &syntax) -> Parse`: the one entry point, given the `Syntax` the parser reads (D90); a dialect's users call `chronicle_authoring::parse(source, &dialect)`. It always returns a tree, plus `errors()`; an editor uses that directly, and a batch tool calls `.into_result()` to get the tree or every error found.
- `Parse`: the immutable green tree and the `Syntax` it was parsed with (`Send + Sync`). `syntax()` gives a navigable tree; `dialect()` is the label of the dialect that produced it; `kind_name()` names dialect-private kinds; `added_constructs()` lists the constructs that have a kind of the dialect's own; `into_result()` turns it into `Result`.
- `ParseError` / `ParseErrors`: typed errors with exact spans (conventions R8, R9). `ParseError::to_diagnostic(source)` converts to the one diagnostic model in `chronicle-diagnostics`, which also renders it. The `chronicle` facade has `render_parse_errors` and `render_short`.
- `Syntax`, its builder and `SyntaxError`, with the grammar vocabulary (`spec`, `operators`, `operator_form`, `names`, `extension`) and the hook API (`hook`: `SyntaxHook`, `ParserApi`, `Reported`). `Dialect` is assembled from a `Syntax` in `chronicle-authoring`. The crate names no dialect and holds no SQL words: every one it reads or expects comes from the `Syntax`.
- `added_constructs(&Syntax)` lists the node kinds a dialect adds beyond the core ones, so lowering can report dialect syntax it does not handle by name.

Nothing else is public: the event stream and the tree builder are internal.

## Terms

These are implementation terms; Chronicle's domain terms are in [GLOSSARY.md](../chronicle/GLOSSARY.md).

- **Trivia**: whitespace and comments. The tree keeps them, the grammar never sees them.
- **Event**: one step of the flat stream the grammar emits: `Start(kind)`, `Token { kind }` (consume the next significant token) or `Finish`. Events carry no text and no spans. They exist so that trivia is placed by one rule in one place (`build_tree`), not by every grammar rule.
- **Input**: the tokens, trivia included, that events refer to, with the dialect's facts about them.
- **Green tree**: Rowan's immutable, shareable tree (`GreenNode`). `build_tree` replays events into one.
- **Parse**: a green tree, its errors and its dialect. Storing the dialect makes it `Send + Sync` and lets it name dialect kinds. `syntax()` makes a navigable red tree from it.

## Why the tree looks the way it does

- **Events.** The grammar speaks only of significant tokens; `build_tree` places trivia by one rule: trivia before a node belongs to the enclosing node, a node never ends in trivia, and leading and trailing trivia belong to `Root`. Before this, 27 call sites inserted trivia by hand, with bugs. Events also keep productions from building unbalanced trees and make the parse easy to test.
- **A homogeneous tree.** Every node is a kind plus ordered children, not a typed struct: `BinaryExpression` has five children (two are whitespace), not `lhs`/`op`/`rhs` fields. That is what makes the tree lossless and lets dialects add node kinds, and why meaning lives in the owned AST (`chronicle-ast`).
- **`ColumnRef > Path > NameRef > Identifier`.** Each level says something binding needs: `ColumnRef` (a column, not a function or table), `Path` (dotted parts belong together), `NameRef` (a use, to be looked up, as against `Name`, a definition), and the token (spelling and quoting). rust-analyzer uses the same shape. In the owned AST `t.a` is one value.

## What parses today

What a dialect's hooks and tables describe, and nothing without one. With `ansi` (`chronicle_dialects::ansi`), which the other built-in dialects extend:

- Queries: `SELECT`, CTEs (`WITH`, `RECURSIVE`, `[NOT] MATERIALIZED`), set operations with precedence, subqueries, joins, windows.
- Expressions through a Pratt parser that reads the dialect's operator table, including `INTERVAL`, typed literals, `ARRAY[...]` and `STRUCT(...)`.
- DML: `INSERT`, `UPDATE`, `DELETE`, `MERGE`. DDL: `CREATE`, `ALTER`, `DROP`.
- Multi-statement files.
- Clauses, statements and expression forms a dialect declares, plus registered extensions.

The built-in dialects (`ansi`, the ANSI SQL baseline; a minimal `postgres`; a small `snowflake`, from its documentation and not verified; and `sqlite`) live in `chronicle-dialects`, with ANSI's grammar tests; the parser's own tests run a small grammar of test hooks (`test_sql`). None of this is a claim of ANSI SQL conformance.

## Recovery

The parser never gives up. After an error it resynchronises at statement, clause and list boundaries, so later independent errors are still reported. Bad input is kept in `Error` nodes, and a token with a lexical error stays in the tree inside an `Error` node, its error reported once, so no source byte is lost.

Between statements (decisions.md D78): stray punctuation before a statement gives one error and the parser skips to the next separator the dialect enables (`Separator`: `;`, or a batch line such as T-SQL's `GO`) or a word that starts a statement the dialect knows, so the statement after it is still parsed. A statement starting with an unknown word is skipped whole to the next separator. A parse error belongs to a statement only if it starts inside it, or right after it with only whitespace and comments between; text between statements that is no statement is kept as `Statement::Error` by lowering.

## Limits

Nesting deeper than `MAX_DEPTH` (5,120 parser steps) is the error `NestingTooDeep`. A parenthesis takes two steps, a prefix operator one and `a IN (SELECT .. WHERE ..)` five, so each construct measured nests at least 1,000 levels deep; SQL that mixes many operators at every level takes more steps a level and stops at roughly 400. Dispatch looks two tokens ahead (`LOOKAHEAD`; a hook may look further); modules aim at about 300 lines. These were chosen, not derived. A left-associative chain is one flat node (M20-15), so its cost is linear in its length: `chronicle parse` parses and prints a chain of 128,000 operators in about 0.5 s and one of 200,000 in about 0.8 s (release build, measured 22 December 2026).

## Layout

`src/grammar/` holds what the engine does around a dialect's constructs, one module per production family: `statement.rs`, `query.rs` (query terms and set operators), `from.rs`, `expr.rs` (the Pratt loop), `name.rs`, `engine.rs` for dispatch, clause slots and the `Rule` interpreter, and `hooks.rs` for running hooks. The hook API is `src/hook.rs`, and `src/syntax/` builds and checks a `Syntax`. Errors are in `src/error.rs`, and their diagnostics in `src/error/diagnose.rs`.

## Changes coming

`engine.rs` still interprets the `Rule` values Snowflake declares. M20-03 ports them to typed hooks and deletes the interpreter (decisions.md D73).
