# M14-04 Go to definition

Type: task
Status: open
Blocked by: chronicle-m14-lsp/02, chronicle-m07-names/03

## Goal

Bring the go to definition to the editor.

## Slice

Go-to-definition on a column jumps to its `CREATE TABLE`, view or CTE, in any file.

## Touches

- references → definitions in the semantic model

## Done when

Tests first (conventions.md).

- an integration test drives the server over stdio and asserts the response

## Docs

- README.md
