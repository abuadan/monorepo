# M5-03 Generated core kind numbers

Type: task
Status: open
Blocked by: chronicle-m05-simplify/01

## Goal

Core `SyntaxKind` numbers are hand-written and the dialect boundary 1024 is defined twice (`PRIVATE_KIND_BASE`, `CORE_END`). Numbers need not be stable (no serialised tree), so derive them and define the boundary once before dialect hooks (M6-03) allocate private kinds.

## Slice

Adding a core kind is one line; no number is typed by hand.

## Touches

- `chronicle-syntax`
- `chronicle-dialect` private-kind allocation

## Done when

Tests first (conventions.md).

- a test asserts every core kind is below the single boundary constant and names round-trip
- hand-written numbers and the duplicate boundary constant are deleted

## Out of scope

- typed private kinds for hooks (M6-03)

## Docs

- design.md: answer to "how is a core kind's number decided"
