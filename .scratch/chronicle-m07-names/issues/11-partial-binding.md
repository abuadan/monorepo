# M7-11 Bind what parsed in a statement with syntax errors

Type: task
Status: open
Blocked by: chronicle-m07-names/06

## Goal

Syntax errors taint, they do not stop (decisions.md, 13 December 2026, D9). Today a statement with a parse error is not bound at all, so its other problems appear only after the syntax is fixed. The same rule holds for the CLI and the LSP; this replaces the CLI/LSP split in M14-02's note.

## Slice

`SELECT amout FROM orders WHERE` (an incomplete `WHERE`) reports the syntax error and the unknown column `amout`; `CREATE TABLE orders (id int, ` records that `orders` exists with its columns `Unknown(SyntaxError)`, so a query reading `orders.id` elsewhere is `Unknown` with that reason, not an error.

## Touches

- lowering keeps the parts of a broken statement that parsed, marking the broken part
- binding checks independent parts fully; facts depending on the broken part are `Unknown(SyntaxError { at })` (M7-06)
- CI still fails on the syntax error itself

## Done when

Tests first (conventions.md).

- test: a syntax error and an independent unknown column are both reported
- test: a reference into a broken definition is `Unknown` with the syntax error as root cause, never a cascading error

## Out of scope

- the LSP itself (M14)

## Docs

- roadmap.md project analysis, pass 1
