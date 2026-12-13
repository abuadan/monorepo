# M7-15 Dialect lowering hooks and Extension declarations

Type: task
Status: open
Blocked by: chronicle-m07-names/08, chronicle-m06-dialects/03

## Goal

Dialect syntax lowers into the owned AST through the same hook that parses it, so nothing a dialect adds stays unchecked by default (decisions.md, 13 December 2026, D21, D23). Split from M7-08, which owns the core AST shape; this removes the M6-03 / M6-04 / M7-08 circle without making M7-02 wait for M6-03.

## Slice

Snowflake's `QUALIFY` lowers to the core `QUALIFY` building block and `@stage` in `FROM` lowers to a relation-producing `Extension` with declared output columns; neither is reported as `DialectSyntax`.

## Touches

- the lowering method on the M6-03 hook trait (`LowerHook`): one hook per construct holds its parsing and its lowering
- dialect spellings bound to core building blocks (D23 item 1); new expression syntax lowered to function or operator calls (D23 item 2)
- `Extension` declarations per kind: relation-producing (inputs, output columns and how each derives, names added to scope, row behaviour), clause (what it sees, what it does), statement (effects) (D23 item 4)
- each hook's lowering added to its `chronicle_parser::added_constructs` entry; undeclared constructs stay `Unknown(NotChecked)` owned by the dialect (D10 item 15)

## Done when

Tests first (conventions.md).

- a test dialect adds a clause that lowers to a core building block and a table source that lowers to a declared `Extension`; neither is reported as `DialectSyntax`
- a construct with no declaration is counted as the dialect's unknown, not Chronicle's

## Out of scope

- binding what an `Extension` declares (each binding slice: M7-03 to M7-05)
- porting the remaining rules to hooks (M6-04)

## Docs

- roadmap.md owned AST
- design.md dialect model
