# M20-11 Engine places and building blocks

Type: task
Status: open
Blocked by: chronicle-m20-base/16 (10 and 16 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`, `chronicle-archive/chronicle-m20-base/issues/16-harden-hooks.md`)

## Goal

A dialect can add syntax at every place the parser engine offers, with the same guarantees 02 proved for statements, and hooks can call the engine's building blocks (D90). This is what 12 needs to write ANSI as hooks and 03 to port the other dialects.

## Slice

A test dialect adds a hook at each place: a clause in `SELECT`'s slot set, an expression atom, a prefix form, an infix form the table cannot express, a table factor, a join and a query term; each uses `p.expr()`, `p.query()`, `p.name_path()` or `p.data_type()` where its construct contains one.

## Touches

- `chronicle-parser`: the places of D90 (clause slot, expression atom and prefix, infix and postfix, table factor, join, query term) beside the existing statement place; a slot set keyed by the hook type that owns it (`.clause::<H>(slot, After(..))`), with no names
- `ParserApi`: `expr()`, `query()`, `data_type()` as entry points whose content the dialect supplies; emitting core node kinds as well as `node::<H>()`
- statement separators and terminators as typed values a dialect enables; recovery's stop set built from them
- `chronicle-dialect-testing`: a shape contract per core node kind, checked on every dialect the harness runs
- build checks per place, as 02 does for statements: undeclared first words, ambiguity, a type registered twice

## Done when

Tests first (conventions.md).

- for each place, the engine's guarantees (D90) are tested with test hooks: progress at the hook's calls to its parser, balanced events, nesting bounded by the nesting limit through `wrap`, node kinds the dialect allocated, word kinds the grammar chooses (D91), exact spans, recovery on the hook's first words
- an expression hook that recurses through `p.expr()` on deeply nested input ends with `NestingTooDeep`, not a stack overflow, in a test thread with the default stack (design.md, "The parser engine", leaves this recursion to this ticket)
- a test dialect enables `GO` as a batch separator, and recovery stops at it
- a test hook that emits a malformed core node (a `WhereClause` with no expression) is reported by the shape contract
- every built-in dialect's harness and corpus results are unchanged

## Out of scope

- moving ANSI to hooks (12); porting the other dialects (03)

## Docs

- design.md "The parser engine" and "Where the code is today"
