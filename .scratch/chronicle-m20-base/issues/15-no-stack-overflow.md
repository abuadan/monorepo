# M20-15 No stack overflow on long input

Type: task
Status: open

## Goal

No input aborts the process (R4, D78). Today a `SELECT 1 + 1 + ...` with 50,000 terms aborts `chronicle --compile` with a stack overflow (exit 134), and 100,000 terms abort `--check` and `--project`. An abort cannot be caught, so it would take down the language server (M30). Nested parentheses and prefix chains are already stopped by the nesting limit (`MAX_DEPTH` in `chronicle-parser/src/parser.rs`); left-associative chains are not, because the tree they build is deep while the parse is not. Found by the review panel on 14 December 2026.

## Slice

The same 200,000-term input gives a result or a typed error under `--compile`, `--check` and `--project`, in a test thread with the default stack.

## Touches

- find every recursion over the tree's depth: CST printing (`--compile` fails first), views, lowering, the owned AST's `Drop`, equality, hashing and visitors, and the binder's walks
- **the rule:** a chain of same-level, left-associative operators (`a + b + c`, `x AND y AND z`, `s || t || u`) is one flat n-ary node in the CST and the owned AST, with its operands and operators in order, so its depth does not grow with its length; real nesting (parentheses, subqueries, prefix chains, mixed levels) stays bounded by `MAX_DEPTH` with the `nesting_too_deep` error. Record the rule in design.md's CST section
- every recursion found above stays recursive over the bounded depth; nothing needs an explicit stack
- `chronicle/tests/invariants.rs`: generated long chains for every binary operator level and every dialect

## Done when

Tests first (conventions.md).

- 200,000-term chains of `+`, `AND`, `||` and `=`-chains in parentheses run through every CLI mode and every library layer without aborting, in a test with the default test-thread stack
- `a + b + c` is one flat node with three operands at their exact spans, and nesting past `MAX_DEPTH` is `nesting_too_deep` at the exact span (R8)

## Out of scope

- fuzzing (later)

## Docs

- design.md CST section (the depth rule); roadmap.md known gaps (remove the row)
