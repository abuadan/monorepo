# M10-05 Write lineage and catalog to the manifest

Type: task
Status: open
Blocked by: chronicle-m10-lineage/04, chronicle-m10-lineage/02

## Goal

**Open (Q6b, grooming item 5):** waits for the manifest's role to be settled.

Implement what 04 decided.

## Slice

`chronicle --project models/ --lineage` writes the catalog and lineage to the manifest in the format chosen in 04 (flag names decided here).

## Touches

- `chronicle-lineage`, `chronicle-catalog`, `chronicle-cli` output

## Done when

Tests first (conventions.md).

- tests read the manifest written for the orders/revenue fixture back and compare it with the expected rows
- the output never contains literal values (R10) and holds nothing its inputs did not (R16)

## Docs

- README.md using it
