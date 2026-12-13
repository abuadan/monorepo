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

- When porting each rule to a typed hook, add its lowering (to its `chronicle_parser::added_constructs` entry) where the owned AST has a shape for it (decided 12 December 2026, user; see 03's note). Every dialect construct left without a lowering stays reported as `NotChecked` `DialectSyntax`; list the ones that remain in this ticket's Answer.
- Prefix and infix forms use the operator table (relative levels compiled to binding powers: design.md operator table, decisions.md "Operator precedence is relative"); a hook is only for forms the table cannot express. `ParserApi` grows here only as ported rules need it.
- **Lexical options as enums, not bools.** `LexicalConfig::backslash_escapes: bool` is converted to the lexer-private `Escapes::{Doubled, DoubledOrBackslash}` by `Escapes::of(&config)` (M5 follow-up, 12 December 2026). When the builder's lexical part is reshaped here, make `Escapes` public and the field's type, delete the conversion, and do the same for `nested_block_comments: bool` (`.skills/rust/data-types`: a meaningful two-way choice is an enum). `Quoted`, `Quoting` and `Escapes` stay lexer-private otherwise: hooks see `TokenKind::String` and `QuotedIdentifier`, never the quoting.

## Done when

Tests first (conventions.md).

- conformance harness and corpus results unchanged for every built-in dialect
- test dialect adds one statement, one clause and one infix form with one hook each
- the `Rule` interpreter, `spec::seq` and string-named extensions are deleted (R14)

## Out of scope

- lowering hooks (filled by M7)
- function catalogs (M8)

## Docs

- design.md dialect model
- decisions.md if anything changes
- chronicle-dialect/KEYWORDS.md
