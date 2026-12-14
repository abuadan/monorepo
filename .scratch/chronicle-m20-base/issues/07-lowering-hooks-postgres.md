# M20-07 Lowering hooks, Postgres first

Type: task
Status: open
Blocked by: chronicle-m20-base/03, chronicle-m20-base/06, chronicle-m20-base/08

## Goal

Dialect syntax lowers into the owned AST through the same hook that parses it, so nothing a dialect adds stays unchecked by default (D21, D23). Lowering is where dialect differences end: everything above it is written once for every dialect. Postgres is the first full dialect (D43), so its syntax comes first.

## Slice

Every Postgres construct in the Postgres corpus that ANSI lacks parses through a Postgres hook and lowers to a core building block, a function or operator call, or a declared `Extension`; none is reported as `DialectSyntax`. Snowflake's `QUALIFY` lowers to the core `QUALIFY` block and `@stage` in `FROM` to a relation-producing `Extension`.

## Touches

- `LowerHook` on the hook types from 02: one hook per construct holds its parsing and its lowering
- dialect spellings bound to core building blocks; new expression syntax lowered to function or operator calls resolved later against the catalog (D23)
- `Extension` declarations per kind: relation-producing (inputs, output columns and how each derives, names added to scope, row behaviour), clause, statement (effects) (D23)
- `chronicle-dialects/src/postgres.rs`: the Postgres syntax the corpus needs (from 03's Answer and 08's run), such as `x::type`, `DISTINCT ON`, `ILIKE`, `RETURNING`, `ON CONFLICT`, array subscripts and `COMMENT ON`; the exact list is this ticket's first output
- each hook's lowering recorded in its `added_constructs` entry; an undeclared construct stays `Unknown(NotChecked)`, owned by the dialect (D10 item 15)

## Done when

Tests first (conventions.md).

- the Postgres corpus lowers with no `DialectSyntax` reasons; every remaining unanalysed part is counted as `NotChecked` with a reason, and the count is recorded in this ticket's Answer
- a test dialect adds a clause that lowers to a core building block and a table source that lowers to a declared `Extension`; neither is reported as `DialectSyntax`
- a construct with no declaration is counted as the dialect's unknown, not Chronicle's
- Snowflake `QUALIFY` and `@stage` are no longer `DialectSyntax`

## Out of scope

- binding what an `Extension` declares (M22)
- function bodies and dynamic SQL (later)

## Docs

- design.md dialect model; `chronicle-ast` `//!` docs (`DialectSyntax` reason text)
