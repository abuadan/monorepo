# M14-02 Language server with diagnostics

Type: task
Status: open
Blocked by: chronicle-m14-lsp/01, chronicle-m07-names/02, chronicle-m07-names/11, chronicle-m13-lint/03

## Goal

The editor shows Chronicle's diagnostics as you type.

## Slice

Editing a model shows syntax, name and lint diagnostics with UTF-16 positions from `LineIndex`; editor settings set rule levels through the same settings value as the CLI (decisions.md D8, M7-10).

## Touches

- the server design and crate chosen in 01; lint switches as server settings

## Done when

Tests first (conventions.md).

- test over stdio: a diagnostic after a non-ASCII character (`'é'`) has the right UTF-16 column
- test over stdio: a rule level set in the editor's settings changes or hides that rule's diagnostic, through the same settings value as the CLI (M7-10)
- test over stdio: editing an unsaved buffer updates its diagnostics without saving

## Note (from M7-01, 12 December; superseded 13 December by D9)

The CLI and LSP now follow one rule: syntax errors taint, they do not stop. Binding what parsed is a core ticket, M7-11, which this ticket uses. Original note:

The CLI does not bind a statement that has a parse error: the parse error is shown, and the statement's other problems (an unknown table, say) appear only once it parses. That is acceptable for the command line. An editor should show both while the user types, so this ticket needs the binder to accept partly parsed statements and check the parts that did parse.

## Out of scope

- type diagnostics (M8) and migration diagnostics (M9): the server shows what the shared checks report once they exist; wiring is a follow-up if it needs new settings

## Docs

- README.md
