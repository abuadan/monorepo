# M14-03 Hover shows types

Type: task
Status: open
Blocked by: chronicle-m14-lsp/02, chronicle-m08-types/02

## Goal

Bring the hover shows types to the editor.

## Slice

Hovering an expression shows its type; hovering a function shows its resolved signature; hovering an object shows its description (decisions.md D17) and, for an uncertain fact, why it is unknown or conflicting (D10 item 31).

## Touches

- semantic model lookup by position

## Done when

Tests first (conventions.md).

- an integration test drives the server over stdio and asserts the response

## Docs

- README.md
