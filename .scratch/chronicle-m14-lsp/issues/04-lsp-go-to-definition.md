# M14-04 Go to definition

Type: task
Status: open
Blocked by: chronicle-m14-lsp/02, chronicle-m07-names/03

## Goal

Jump from any name to where it is defined, across files.

## Slice

Go-to-definition on a column jumps to its `CREATE TABLE`, view or CTE, in any file.

## Touches

- references → definitions in the semantic model

## Done when

Tests first (conventions.md).

- test over stdio: go to definition on a column jumps to its `CREATE TABLE` in another file, on a CTE name to the CTE, on a view to the view
- test over stdio: an unresolved name returns no location, not an error

## Docs

- README.md
