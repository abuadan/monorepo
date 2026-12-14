# M22-10 Bind what parsed in a broken statement

Type: task
Status: open
Blocked by: chronicle-m22-binding/09

## Goal

Syntax errors taint, they do not stop (D9). Today a statement with a parse error is not bound at all, so its other problems appear only after the syntax is fixed. The same rule holds for the CLI and the language server.

## Slice

`SELECT amout FROM orders WHERE` (an incomplete `WHERE`) reports the syntax error and the unknown column `amout`; `CREATE TABLE orders (id int, ` records that `orders` exists with its columns `Unknown(SyntaxError)`, so a query reading `orders.id` elsewhere is `Unknown` with that root, not an error.

## Touches

- lowering keeps the parts of a broken statement that parsed, marking the broken part
- binding checks independent parts fully; facts depending on the broken part are `Unknown(SyntaxError { at })`
- the run still fails on the syntax error itself

## Done when

Tests first (conventions.md).

- a syntax error and an independent unknown column are both reported
- a reference into a broken definition is `Unknown` with the syntax error as root, never a cascading error

## Out of scope

- the language server (M30)

## Docs

- `chronicle-ast` `//!` docs
