# M13 Lint

Part of the Chronicle roadmap ([roadmap.md](../../rust/crates/chronicle/roadmap.md)). Design: [design.md](../../rust/crates/chronicle/design.md). Rules: [conventions.md](../../rust/crates/chronicle/conventions.md).

## Goal

Habits rules ship in `chronicle-lint`, a crate on top of the core that plugs into the core checks mechanism (M7-10; decisions.md, 13 December 2026, D8, D22). The first rules make every script safe to rerun after a partial failure: warnings, with fixes, for statements that fail the second time.

## What a user can do when it is done

`chronicle --dialect postgres --project models/` warns about `DROP TABLE x` and offers `DROP TABLE IF EXISTS x`; `--allow drop-without-if-exists` hides that rule (the core switch from M7-10), and `--no-lint` hides all habits rules.

## Done when

- each lint fires only where the dialect supports the guard
- each lint carries a fix that inserts the guard
- every rule has a default level and can be turned off or made an error on the CLI and in the language server, through the core settings value (D8); where settings are stored is open (grooming item 4)
- `chronicle-lint` uses only public API (D22)

## Notes

Comes right before the editor (M14), which shows lints through the same rule switches. Needs only the owned AST for DDL (M7-08) and the core checks mechanism (M7-10), so it can start earlier if wanted.

Detailed design: `roadmap.md (editor and lint section)`.

Other habits rules planned here: a missing partition or clustering filter (M13-05; moved from M12; needs no statistics, D16); relying on an unenforced key (M13-06; D7, D8). **Open (grooming item 8):** data-safety rules, and whether the rerun-safety fix should ever offer `IF EXISTS` on a drop that loses data.

Candidate lint (from M7-01, user note): one table name defined in several schemas or catalogs (`staging.orders`, `marts.orders`). Unknown-table suggestions already search every schema and show all of these; a warning would surface the habit, since such tables should usually be named differently or always be written fully qualified.

## Tickets

- [M13-01 chronicle-lint and DROP without IF EXISTS](issues/01-lint-crate-drop-if-exists.md)
- [M13-02 CREATE and ALTER guards, declared per dialect](issues/02-create-alter-guards.md)
- [M13-03 Turning lint rules on and off](issues/03-rule-switches.md)
- [M13-04 Name unnamed subqueries and columns](issues/04-name-unnamed-lineage-steps.md)
- [M13-05 Missing partition or clustering filter](issues/05-missing-partition-filter.md)
- [M13-06 Research: what counts as relying on an unenforced key](issues/06-relying-on-unenforced-key.md)
