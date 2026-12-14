# M14-03 Hover shows types

Type: task
Status: open
Blocked by: chronicle-m14-lsp/02, chronicle-m08-types/02, chronicle-m08-types/03

## Goal

Hovering shows what Chronicle knows: types, signatures, descriptions and why a fact is uncertain.

## Slice

Hovering an expression shows its type; hovering a function shows its resolved signature; hovering an object shows its description (decisions.md D17) and, for an uncertain fact, why it is unknown or conflicting (D10 item 31). **Open (grooming item 4):** explaining a fact (D10 item 31) has no ticket yet; until it does, hover shows the fact's state and reason only.

## Touches

- semantic model lookup by position

## Done when

Tests first (conventions.md).

- test over stdio: hover on `a + b` shows its type, on a built-in function its resolved signature, on a table with a description that description
- test over stdio: hover on a column whose type is `Unknown` shows the state and its reason

## Docs

- README.md
