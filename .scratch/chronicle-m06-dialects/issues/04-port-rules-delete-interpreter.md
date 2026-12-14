# M6-04 Port all rules and delete the interpreter

Type: task
Status: open
Blocked by: chronicle-m06-dialects/03

## Goal

One mechanism (decided): hooks replace the `Rule` interpreter entirely (~150 KB in `spec.rs`, `dialect.rs`, `syntax.rs`, `grammar/engine.rs`).

## Slice

A dialect author adds a statement, a clause at a slot and an operator, each with one typed hook or table entry.

## Touches

- `chronicle-dialect`
- `chronicle-parser` grammar engine
- every built-in dialect file

## Notes

- Port parsing only (decisions.md, 13 December 2026, D21). Lowering each construct to the AST is M7-15. Every dialect construct stays reported as `NotChecked` `DialectSyntax` until then; list them in this ticket's Answer so M7-15 knows what to lower.
- Prefix and infix forms use the operator table (relative levels compiled to binding powers: design.md operator table, decisions.md "Operator precedence is relative"); a hook is only for forms the table cannot express. `ParserApi` grows here only as ported rules need it.
- **Lexical options as enums, not bools.** `LexicalConfig::backslash_escapes: bool` is converted to the lexer-private `Escapes::{Doubled, DoubledOrBackslash}` by `Escapes::of(&config)` (M5 follow-up, 12 December 2026). When the builder's lexical part is reshaped here, make `Escapes` public and the field's type, delete the conversion, and do the same for `nested_block_comments: bool` (`.skills/rust/data-types`: a meaningful two-way choice is an enum). `Quoted`, `Quoting` and `Escapes` stay lexer-private otherwise: hooks see `TokenKind::String` and `QuotedIdentifier`, never the quoting.

## Done when

Tests first (conventions.md).

- conformance harness and corpus results unchanged for every built-in dialect
- test dialect adds one statement, one clause and one infix form with one hook each
- the `Rule` interpreter, `spec::seq` and string-named extensions are deleted (R14)

## Out of scope

- lowering to the AST, `Extension` kinds and binding declarations (M7-15, D21, D23)
- built-in function declarations (M8)

## Docs

- design.md dialect model
- decisions.md if anything changes
- chronicle-dialect/KEYWORDS.md
