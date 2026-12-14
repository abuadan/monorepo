# M14-05 Completion

Type: task
Status: open
Blocked by: chronicle-m14-lsp/02, chronicle-m07-names/04

## Goal

Complete names from the scopes and the catalog while typing.

## Slice

Completion offers in-scope tables, columns, CTEs and aliases.

## Touches

- scopes and catalog; hooks expose only their first words (accepted loss)

## Done when

Tests first (conventions.md).

- test over stdio: after `FROM`, relations from the catalog are offered; after `o.`, only the columns of `o`'s relation
- test over stdio: names out of scope (another query's CTE) are not offered

## Docs

- README.md
