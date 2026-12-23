# Hardening-03 Nesting: valid SQL parses, however deep

Type: task
Status: resolved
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

- 22 December 2026, part 1 (measuring) is done: [research-nesting-stack.md](../research-nesting-stack.md). 1,000 levels of every construct do not fit a 2 MB stack, nor 8 MB. Lowering overflows first for most constructs, not parsing: `a = ANY (SELECT ..)` reaches 177 levels in dev, 184 in release and 96 unoptimised. Cheap changes gain about a third where five times is needed. All 42 constructs survive 1,000 levels in every phase on a 24 MB stack. The user approved the `stacker` crate for parts 2 to 4 on the same day: the stack grows where a deep query needs it, with one limit of 1,000 levels.

## Design (proposed, 22 December 2026, on M20-17)

**One counter, as today.** Nesting keeps being counted where it is counted now (`Parser::enter_nesting`), so D90's guarantee, the places and `UNCOUNTED_NODES` do not change. Only `MAX_DEPTH` changes, from 256 to 5,120 parser steps. The worst measured construct takes five steps a level, so every measured construct reaches at least 1,000 levels; parentheses reach about 2,500. This replaces part 2 (a count per SQL level): that needs a second counter and a rule for which hook steps are "SQL", and gains only a rounder number in the message.

**The stack grows** (`stacker::maybe_grow`) in one helper in `chronicle-syntax`, the crate below both users, called at:

- the parser: `Parser::nested`, and where `ParserApi::enter` and `ParserApi::wrap` count a level
- lowering: `Lowerer::expr` and `Lowerer::query_operand` (nested brackets never pass `Lowerer::query`)
- the visitors: `walk::expr`, `walk::query_body`, and the same two for `VisitMut`
- `Clone`, `Debug`, `PartialEq` and `Hash` of `Expr`, `Query` and `Chain`, written by hand on these three structs only, destructured without `..`, so that a new field does not compile until it is handled. `ExprKind` and `QueryBody` keep their derives. Every cycle of the AST passes one of the three

**What cannot grow** sets the ceiling: dropping the tree is rowan's own recursion, about 96 bytes for each nested node in dev. By calculation, 5,120 steps need at most about 1.3 MB of a 2 MB stack in dev and release. An unoptimised build needs more, so `Parse` frees its tree in a loop. A `SyntaxNode` that outlives its `Parse` is still freed by recursion: safe in dev and release, not in an unoptimised build, and documented.

**The message** says that this is Chronicle's limit and not the database's, and names no number of SQL levels.

**Commits**

1. The growing stack, the loop that frees `Parse`, the new limit and the message. Files: `chronicle-syntax` (helper, and its row in design.md's crate map), `chronicle-parser/src/{parser,hook,error,lib}.rs`, `chronicle-ast/src/{expr,query,lib,visit}.rs`, `chronicle-ast/src/lower/{expr,query}.rs`, `Cargo.toml`, `BUILD.bazel` and the lock files, the nesting tests, design.md, `chronicle-parser/README.md`
2. A loop for the CLI's `print_tree` (after 05). Files: `chronicle-cli`

**To verify, not assumed**: the drop cost for each step and not each SQL level, with a construct that takes one step a level (5,120 deep) and a hook that opens its `UNCOUNTED_NODES` at every level, and a lower limit if either does not fit; that only inputs that were too deep parse differently (the M20 parser comparison); the ceiling and the 1,000 levels for all 42 constructs plus `MERGE`, `INSERT`, `UPDATE` and column defaults on a 2 MB thread; that ordinary queries parse no slower (Criterion, on a quiet machine; over 10% needs the user's ruling); that `stacker` builds under Bazel.

## Answer

**Part 1.** As designed: one limit of 5,120 parser steps, a stack that grows, and an error that says it is Chronicle's limit. `Lowerer::query` and `walk::query` also grow the stack, which the design had missed: a CTE inside a CTE passes neither `query_operand` nor `query_body`.

Two costs that the limit of 256 had hidden, both fixed here:

- recovery read again every token of a failed construct to find its open brackets, so thousands of nested constructs that fail together each read the whole source. The parser now keeps the open brackets as it consumes tokens
- rowan's node cache walks everything below each of its nodes whenever its table grows. `tree.rs` puts the green tree together itself and shares only tokens. 1 MB of statements nested 5,000 deep, all different, parses in 0.29 s instead of 13.9 s

**Part 2.** `print_tree` is a loop.

**Known.** A `SyntaxNode` that outlives its `Parse` is freed by rowan's recursion, which overflows a 2 MB stack in an unoptimised build once the tree is thousands of nodes deep; dev and release builds free it safely.

**Checks**, on `8349b7d`: 39,705 inputs in four dialects give the same trees and errors as before; parsing the real SQL among them (1.1 MB) takes 1% to 4% longer. 893 Cargo tests, clippy, docs and formatting clean, 42 of 42 Bazel targets.
