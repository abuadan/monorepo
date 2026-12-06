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

## Out of scope

- type diagnostics (M8) and migration diagnostics (M9): the server shows what the shared checks report once they exist; wiring is a follow-up if it needs new settings

## Docs

- README.md
