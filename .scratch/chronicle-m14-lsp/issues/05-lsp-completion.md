# M14-05 Completion

Type: task
Status: open
Blocked by: chronicle-m14-lsp/02, chronicle-m07-names/04

## Goal

Bring the completion to the editor.

## Slice

Completion offers in-scope tables, columns, CTEs and aliases.

## Touches

- scopes and catalog; hooks expose only their first words (accepted loss)

## Done when

Tests first (conventions.md).

- an integration test drives the server over stdio and asserts the response

## Docs

- README.md
