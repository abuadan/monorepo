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

- Prefix and infix forms use the operator table (relative levels compiled to binding powers: design.md operator table, decisions.md "Operator precedence is relative"); a hook is only for forms the table cannot express. `ParserApi` grows here only as ported rules need it.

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
