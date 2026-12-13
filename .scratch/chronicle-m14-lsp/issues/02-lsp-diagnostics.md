# M14-02 Language server with diagnostics

Type: task
Status: open
Blocked by: chronicle-m14-lsp/01, chronicle-m07-names/02, chronicle-m13-lint/03

## Goal

Bring the language server with diagnostics to the editor.

## Slice

Editing a model shows syntax, name and lint diagnostics with UTF-16 positions from `LineIndex`; editor settings turn lint rules on and off through the same `LintConfig` as the CLI.

## Touches

- the server design and crate chosen in 01; lint switches as server settings

## Done when

Tests first (conventions.md).

- an integration test drives the server over stdio and asserts the response

## Note (from M7-01, 12 December)

The CLI does not bind a statement that has a parse error: the parse error is shown, and the statement's other problems (an unknown table, say) appear only once it parses. That is acceptable for the command line. An editor should show both while the user types, so this ticket needs the binder to accept partly parsed statements and check the parts that did parse.

## Out of scope

- type diagnostics (M8) and migration diagnostics (M9): the server shows what the shared checks report once they exist; wiring is a follow-up if it needs new settings

## Docs

- README.md
