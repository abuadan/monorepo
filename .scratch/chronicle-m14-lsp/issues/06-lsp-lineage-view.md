# M14-06 Lineage view

Type: task
Status: open
Blocked by: chronicle-m14-lsp/02, chronicle-m10-lineage/02

## Goal

Show a column's lineage in the editor.

## Slice

A command shows the lineage of the column under the cursor.

## Touches

- `chronicle-lineage` graph

## Done when

Tests first (conventions.md).

- test over stdio: the lineage request for `revenue.total` returns its source columns, direct flow marked apart from filter and join edges (M10-02)
- the request and response shape is documented in the ticket's Answer

## Docs

- README.md
