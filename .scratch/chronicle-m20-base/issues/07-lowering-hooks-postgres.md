# M20-07 Lowering hooks: the mechanism, with Snowflake `QUALIFY`

Type: task
Status: open
Blocked by: chronicle-m20-base/03 (10 and 17 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`, `chronicle-archive/chronicle-m20-base/issues/17-owned-ast-statements-and-effects.md`)

## Goal

Dialect syntax lowers into the owned AST through the same hook that parses it, so nothing a dialect adds stays unchecked by default (D21, D23, D90). Lowering is where dialect differences end: everything above it is written once for every dialect. This ticket builds the mechanism with one tracer. Postgres's constructs are 19, 20, 32 and 21. Split on 14 December 2026.

## Slice

Snowflake's `QUALIFY` parses through its hook and lowers to the core `QUALIFY` block (17), so it is no longer `DialectSyntax`.

## Touches

- `chronicle-ast`: `LowerHook` and `Lowering` (node kind to `LowerHook`), validated against the dialect's `Syntax`; `lower(&parse, &lowering, &name_rules)` (D90)
- one registration per construct: `.statement(P)` and the other places need `P: SyntaxHook + LowerHook` where the construct has a kind of the dialect's own. A construct not lowered yet says so in its `LowerHook`, and is counted as `DialectSyntax` (D90; R15)
- ANSI's constructs are hooks since 12, so they need registering too. A hook with a core kind (`core_kind()`) is lowered by its kind, in `chronicle-ast`, and needs no `LowerHook`; only a dialect's own node kinds do. So a dialect's own `INSERT` lowers with no code of its own. This ticket amends D21 and D90, "Assembly", to say so (approved 23 December 2026)
- a core kind built with a dialect's own words (`WhereClause`, `GroupByClause`, `CastExpr`) lowers by its kind, whatever words it was written with; today `Lowerer::condition` and its neighbours expect ANSI's words and report `Other` (M20 round 1 review, J10). An operator's node is the exception: its meaning comes from its form (33)
- `added_constructs` and `DialectForm` leave `chronicle-ast`: lowering finds a construct's hook through `Lowering`, and `NotCheckedReason` names the construct by its hook type
- the dialect's name is kept as a `DialectLabel`, not a `String`, where a value carries it: `NotCheckedReason::DialectSyntax { dialect }` in `chronicle-ast`, which is public and comparable, and the binder's `DefaultSchema` (`chronicle-binder/src/error.rs`), so it can be shown but not branched on (D21; M20-10 review, J15)
- statement-effect declarations in `chronicle-authoring`, as dialect declarations, not code (D90, D23); a dialect statement with no declaration stays `Unknown(NotChecked)`, owned by the dialect (D10 item 15)

## Done when

Tests first (conventions.md).

- Snowflake `QUALIFY` lowers to the core block, and is no longer `DialectSyntax`
- a test dialect adds a clause that lowers to a core building block, and a statement with a declared effect; neither is reported as `DialectSyntax`
- a construct with no declaration is counted as the dialect's unknown, not Chronicle's
- every hook that already exists (ANSI's constructs, SQLite `PRAGMA` and the ported rules) is registered once, with its `LowerHook`, or with none where its kind is a core kind

## Out of scope

- Postgres's constructs (19, 20, 32, 21)
- Snowflake `@stage` and the content of relation-producing `Extension` declarations: when the first dialect needs one
- binding what an `Extension` declares (M22); function bodies and dynamic SQL (later)

## Docs

- design.md dialect model; `chronicle-ast` `//!` docs (`DialectSyntax` reason text)

## Comments

- 21 December 2026: the M20-10 review panel (`.scratch/chronicle-reviews/2026-12-21-docs/m20-10-panel/judge.md`, J15) left the label stored as a `String` to this ticket; Touches list it.
