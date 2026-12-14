# M20-03 Port every rule to hooks and delete the interpreter

Type: task
Status: open
Blocked by: chronicle-m20-base/02

## Goal

One mechanism: typed hooks replace the `Rule` interpreter entirely (D73; about 150 KB in `spec.rs`, `dialect.rs`, `syntax.rs` and `grammar/engine.rs`). Lexical and operator choices that today leak into every dialect become dialect data.

## Slice

A dialect author adds a statement, a clause at a slot and an infix form, each with one typed hook or table entry; and the ANSI dialect stops accepting what is not ANSI.

## Touches

- `chronicle-dialect`, the `chronicle-parser` grammar engine, every built-in dialect file
- operator levels stay relative (a level tighter or looser than another, never a number); prefix and infix forms use the operator table, and a hook is only for forms the table cannot express
- **gating today's leaks** (roadmap.md known gaps): Postgres's `x::type` cast moves out of the ANSI operator table into the dialects that have it; `$` as a word character becomes a lexical option of Postgres and Snowflake only
- **removing an ANSI form**: a dialect can drop an inherited expression form (`STRUCT(..)`, `DATE '..'`)
- **lexical options as enums**: make the lexer's `Escapes::{Doubled, DoubledOrBackslash}` public and the type of the field that is today `backslash_escapes: bool`, deleting `Escapes::of(&config)`; the same for `nested_block_comments: bool`. `Quoted`, `Quoting` and `Escapes` otherwise stay lexer-private: hooks see `TokenKind::String` and `QuotedIdentifier`, never the quoting.
- `ParserApi` grows only as ported rules need it

## Notes

- Parsing only. Every dialect construct stays reported as `DialectSyntax` until 07 lowers it; list them in this ticket's Answer so 07 knows what to lower.
- The `IF [NOT] EXISTS` guards also leak into ANSI; they move with the guard rules in M26, not here.

## Done when

Tests first (conventions.md).

- conformance harness and corpus results unchanged for every built-in dialect, except the gated forms, each with a test showing it rejected in `ansi` and accepted in its dialect
- a test dialect adds one statement, one clause and one infix form with one hook each, and removes one inherited expression form
- the `Rule` interpreter, `spec::seq` and string-named extensions are deleted (R14)

## Out of scope

- lowering, `Extension` declarations and binding needs (07)
- built-in function declarations (M23)

## Docs

- design.md dialect model and operator precedence (remove `::` from the ANSI table)
- `chronicle-parser/README.md` (Changes coming), `chronicle-lexer/LEXING.md`, `chronicle-dialect/KEYWORDS.md`
- roadmap.md known gaps
