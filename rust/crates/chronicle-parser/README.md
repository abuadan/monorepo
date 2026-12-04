# Chronicle parser proof of concept

This crate family is a clean-slate SQL frontend experiment and is intentionally
separate from `sql_core`, `sql_expr`, and `sql_parser`.

Chronicle's goal is project-wide SQL analysis, not just parsing a query for
display. The lossless CST is the internal base from which Chronicle can derive
purpose-built structures for query planners or execution engines, column
lineage, and cross-file validation. That validation should catch cases where a
column is dropped or renamed upstream while downstream SQL still refers to its
old name. The CST need not be exported or persisted. Live warehouse/database
and blob-storage metadata providers are future work; the first project-analysis
layer should work from SQL files and explicit metadata.

The current vertical slice demonstrates a handwritten recursive-descent parser
that emits syntax events, followed by a separate sink that builds a Rowan tree.
`chronicle-lexer` exposes a two-stage pipeline. `Scanner` emits raw source
extents, byte lengths, and scanner error facts. `Lexer` classifies candidate
slices without changing their extents and attaches borrowed source text and
absolute half-open byte spans. The parser's `Input` lexes the whole source up front, applies dialect
punctuation interpretation, and gives grammar rules only significant tokens; the
tree sink places whitespace and comments.
`chronicle-syntax` defines Rowan's language adapter and syntax kinds.

The current scanner/classifier contract is documented in
[`chronicle-lexer/LEXING.md`](../chronicle-lexer/LEXING.md). It records current
behavior but does not claim SQL conformance; the authoritative SQL lexical
reference and boundary-validation method remain to be chosen.

The query grammar is organized as statement -> query -> optional WITH/CTEs ->
query expression -> query primary -> SELECT core or parenthesized query.
SELECT clause parsing is in a separate grammar module. The current subset handles
simple select items, a simple FROM reference, set-operation sequences, CTEs, and
parenthesized queries. It does not yet parse SQL expressions, subqueries inside
expressions, joins, or the full clause grammar.

A dialect is data built with `Dialect::builder` (see `chronicle-dialect`): reserved,
non-reserved and un-reserved words plus a word prefix such as `@`, validated by `build()`.
The Snowflake example reserves `QUALIFY`, lets `@` begin a stage reference, and uses a small
`QUALIFY` clause in the SELECT grammar module. This is only a wiring demonstration, not a claim
of SQL-standard compliance or complete Snowflake support. Grammar additions
are explicit parser extension points; arbitrary plugin-defined productions
remain future work.

The intended round-trip invariant is that concatenating all leaf token text
reproduces the original source exactly. Rowan node ranges are derived from
those token widths. Engine implementations may be used in development for
differential testing, but are not runtime dependencies or parser authorities.

## Diagnostics

Parser and lexer failures carry half-open UTF-8 byte spans into the original
SQL. Parse errors implement Miette's `Diagnostic` interface; the parser does
not retain or embed a copy of the source in the Rowan tree. The `chronicle`
facade can render an error with its source excerpt and label:

```rust
let sql = "SELECT FROM t";
let error = chronicle::parse(sql, chronicle::Dialect::STANDARD).unwrap_err();
eprintln!("{}", chronicle::render_parse_error(&error, "query.sql", sql));
```

An unexpected token is labeled across its full token span. An error at end of
input uses a zero-width span right after the last token (not after trailing whitespace or
comments), drawn as an underline of that token; unterminated strings and comments are labeled
from their opening delimiter through EOF. `parse` returns every error as one `ParseErrors` value (call `first()` for just the first); an
unclosed `(` is an `UnclosedDelimiter` error that also points at the opening parenthesis.
`parse_with_recovery` returns a `Parse`, a lossless partial tree plus every error it
found (it holds the immutable green tree, so it is `Send + Sync`; `syntax()` gives a navigable
tree cheaply): after the first failure the rest of the input is consumed into one
`Error` node, and a token with a lexical error is kept in that node so no
source byte is lost. Finer-grained resynchronisation (reporting later
independent errors) is not implemented yet.
For a missing SELECT-list item, the diagnostic also explains the role of that
list in the query. Column-name typo suggestions will require later scope and
schema resolution so suggestions can be grounded in columns actually visible
at that location.

## Command-line runner

Build the `chronicle` binary from the Rust workspace:

```sh
cargo build -p chronicle
```

Then parse a file, recursively scan a directory for `.sql` files, or provide a
query directly:

```sh
cargo run -p chronicle -- --compile ./query.sql
cargo run -p chronicle -- --compile ./sql-examples/
cargo run -p chronicle -- --query 'SELECT a FROM t'
```

The current command prints the Rowan CST and each token's source range. A
directory is currently parsed file by file; this does not yet resolve
cross-file dependencies, compute lineage, or validate downstream columns.
Those are Chronicle's project-analysis goal. Errors are rendered with the
source name and SQL excerpt. `--dialect standard` is the
default; `--dialect snowflake-poc` selects the current demonstration dialect.
The latter is a wiring example, not complete Snowflake support. A directory
run continues through all discovered SQL files and exits unsuccessfully if any
file cannot be read or parsed.
