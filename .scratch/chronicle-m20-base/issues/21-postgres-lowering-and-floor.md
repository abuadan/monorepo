# M20-21 Postgres lowering and M20's floor

Type: task
Status: open
Blocked by: chronicle-m20-base/07, chronicle-m20-base/32 (19 is resolved and archived: `chronicle-archive/chronicle-m20-base/issues/19-postgres-statement-hooks.md`)

## Goal

Every Postgres construct that parses lowers into the owned AST, and M20's exit floor is met and recorded (D23, D86; M20 spec). Split from 07 on 14 December 2026.

## Slice

Every statement of the frozen corpus (18) that parses lowers with no `DialectSyntax` reason.

## Touches

- a `LowerHook` for each Postgres hook from 19, 20, 30 and 32 whose node kind is Postgres's own (07): to a core building block or statement node (17's, such as `GRANT` or `VALUES`), a function or operator call resolved later against the catalog, or a declared `Extension` (D23)
- statement-effect declarations for the Postgres statements (07's mechanism)
- whatever the remaining failing statements need, until the floor is met

## Done when

Tests first (conventions.md).

- at least 95% of the frozen corpus's statements parse with `--dialect postgres`; each statement that still fails is listed in this ticket's Answer, with a follow-up ticket or the reason it is left
- every statement that parses lowers with no `DialectSyntax` reasons; the `NotChecked` count is recorded in this ticket's Answer per owner (Chronicle or the dialect) and per construct
- wrong acceptance is measured on the mixed, generated and typo sets of 30 and recorded in this ticket's Answer; no statement on the rejected list is accepted; operators group as in Postgres's grammar (D86)
- the upstream sqlparser-rs Postgres rate is no lower than M20's starting point (18)
- the parse rate is reported overall and per source

## Out of scope

- binding what an `Extension` declares (M22)

## Docs

- roadmap.md (M20's state), README.md (Today: the measured rate)
