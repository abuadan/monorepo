# Hardening-03 Nesting: valid SQL parses, however deep

Type: task
Status: open
Blocked by: none

## Goal

Valid SQL must parse (ruling, spec.md). The nesting limit exists only so that no input overflows the stack; it is no opinion about SQL, and it is the same for every dialect.

## Slice

`MAX_DEPTH` (`chronicle-parser/src/parser.rs`) is 256 parser steps, chosen and not derived (`chronicle-parser/README.md`). Reproduced, the nesting it allows: `IN (SELECT ..)` 50, `(a AND (..))` 63, scalar subqueries 84, `FROM` subqueries, CTEs, calls and parentheses 127, `CASE` and `NOT` 254. SQL Server documents 32 nested subqueries; Oracle 255 levels in `WHERE` and none in the top-level `FROM`; SQLite an expression depth of 1,000; Postgres a configurable stack limit. No number was found for BigQuery or Snowflake. Generated SQL (nested `REPLACE` calls, bracketed `AND`/`OR`, inlined models, nested `CASE`) can pass 50.

The target is at least 1,000 levels of every construct, the largest number published.

## Parts

1. **Measure.** In a scratch copy with `MAX_DEPTH` raised: how deep each construct nests before the stack overflows, in debug and release, with 2 MB and 8 MB stacks, for parsing, tree building, views, lowering, visiting, `Debug`, equality and drop. Record the table in the Answer and choose the design from it: smaller frames, a loop in place of recursion, or a stack that grows (`stacker`, which needs approval). If 1,000 is out of reach, stop and ask
2. **Count SQL levels.** Each SQL level counts once, whatever the grammar's own steps; a separate guard protects the stack. This revisits `UNCOUNTED_NODES` in `hook.rs` (M20-12)
3. **The error.** It names what is nested too deeply and says that this is Chronicle's limit, never that a database would reject the query
4. **One source.** Tests read the limit instead of repeating 256 (`chronicle-dialects/tests/grammar/main.rs`, `nesting_past_the_limit_is_a_typed_error_not_a_stack_overflow` in `expressions.rs`)

## Done when

Tests first (conventions.md).

- each construct above, nested to the target, goes through every CLI command and every library layer in a debug build on a test thread's default stack
- past the limit, each construct gives the typed error at its exact span, with no abort

## Out of scope

- a lint that discourages deep nesting (M26)

## Docs

- design.md ("Chains and depth", "The stack is bounded"), `chronicle-parser/README.md`; D90's "nesting limit" if its meaning changes

## Comments

- 22 December 2026, part 1 (measuring) is done: [research-nesting-stack.md](../research-nesting-stack.md). 1,000 levels of every construct do not fit a 2 MB stack, nor 8 MB. Lowering overflows first for most constructs, not parsing: `a = ANY (SELECT ..)` reaches 177 levels in dev, 184 in release and 96 unoptimised. Cheap changes gain about a third where five times is needed. All 42 constructs survive 1,000 levels in every phase on a 24 MB stack. The design for parts 2 to 4 waits for the user's ruling.
