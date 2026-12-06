# M10-02 Column lineage for a project

Type: task
Status: open
Blocked by: chronicle-m10-lineage/01, chronicle-m07-names/02

## Goal

The user-visible lineage graph: output column → input columns, across files.

## Slice

`chronicle --project models/ --lineage revenue.total` prints the columns it flows from, separating direct flow from columns that only filter or join.

## Touches

- new crate `chronicle-lineage`: one graph type for CLI and LSP
- statement- and file-level lineage
- CLI text rendering

## Done when

Tests first (conventions.md).

- test: lineage through a view and a CTE chain across two files
- test: filter and join edges marked separately
- CLI snapshot test of the text output

## Out of scope

- broken edges (03)
- export (05)

## Docs

- README.md crates table
