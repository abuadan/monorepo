# Hardening-25 Parser state that cannot be half-built

Type: task
Status: open
Blocked by: chronicle-m20-base/03

## Goal

The parser's own types admit no placeholder (R14).

## Touches

- `HookSlot::new` (`hook.rs`) stores `HookKind::Own(SyntaxKind::Error)` and patches it later. Declared and compiled slots are two types
- `Binding` uses 0 for "no operand", and `Ternary { optional: bool }`. Enum variants
- checkpoints, positions and hook indexes are plain `usize`. Newtypes
- `SlotSet.of_a_query` is a bool a later pass sets. Set it at construction
- `Form` can be empty. A non-empty type

## Done when

- trees, errors and messages are unchanged
