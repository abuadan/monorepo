# M13 Lint

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

Lint rules are packaged with the editor and shown or hidden per rule by the user. The first rules make every script safe to rerun after a partial failure: warnings, with fixes, for statements that fail the second time.

## What a user can do when it is done

`chronicle --dialect postgres --project models/` warns about `DROP TABLE x` and offers `DROP TABLE IF EXISTS x`; `--allow drop-without-if-exists` hides that rule, and `--no-lint` hides all of them.

## Done when

- each lint fires only where the dialect supports the guard
- each lint carries a fix that inserts the guard
- lints are on by default (decisions.md, 5 December) and each rule can be turned off on the CLI and in the language server, with no config file

## Notes

Comes right before the editor (M14), which shows lints through the same rule switches. Needs only the owned AST for DDL (M7-08), so it can start earlier if wanted.

Detailed design: `roadmap.md (editor and lint section)`.

Candidate lint (from M7-01, user note): one table name defined in several schemas or catalogs (`staging.orders`, `marts.orders`). Unknown-table suggestions already search every schema and show all of these; a warning would surface the habit, since such tables should usually be named differently or always be written fully qualified.

## Tickets

- [M13-01 chronicle-lint and DROP without IF EXISTS](issues/01-lint-crate-drop-if-exists.md)
- [M13-02 CREATE and ALTER guards, declared per dialect](issues/02-create-alter-guards.md)
- [M13-03 Turning lint rules on and off](issues/03-rule-switches.md)
- [M13-04 Name unnamed subqueries and columns](issues/04-name-unnamed-lineage-steps.md)
