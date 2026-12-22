# Hardening-26 Parser invariants hold in release too

Type: task
Status: open
Blocked by: chronicle-m20-base/03

## Goal

A broken invariant is impossible, or is seen; it is never carried on with.

## Touches

- `build_tree` (`tree.rs`) and `leave_nesting_by` (`parser.rs`) check only in debug builds and then go on (the subtraction can wrap in release), and others use `saturating_sub`. Guard types that restore the depth on drop. 03 may already change the depth counter
- `bump_as` and `bump_name` do nothing at the end of input. Return whether they consumed
- `parse_events` (`grammar.rs`) closes any open node at the end, which can hide an unbalanced production. A test shows that only recovery needs it

## Done when

Tests first (conventions.md), run in release as well where the behaviour differs.
