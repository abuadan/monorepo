# M13-03 Turning lint rules on and off

Type: task
Status: open
Blocked by: chronicle-m13-lint/01

## Goal

Users choose which rules they see. Every rule's level is switchable, correctness included (decisions.md, 13 December 2026, D8). The core checks mechanism (M7-10) owns the settings value and `--allow`/`--deny` for every rule (ownership clarified 14 December 2026); this ticket adds switching the whole habits family. Where settings are stored (config file or not) is open: grooming item 4.

## Slice

`chronicle --project models/ --no-lint` hides every habits rule and leaves correctness rules at their levels; `--allow drop-without-if-exists` and `--deny drop-without-if-exists` (from M7-10) work on lint rules as on any other. Library users set the same core settings value.

## Touches

- the core settings value (M7-10): a level for a whole family
- `chronicle-cli` `--no-lint`

## Done when

Tests first (conventions.md).

- test: `--no-lint` hides habits rules and leaves correctness rules at their levels
- test: `--allow` and `--deny` on a lint rule behave as on a correctness rule (no lint-specific code path)
- test: `--no-lint --deny drop-without-if-exists` makes that rule an error and hides the other habits rules; `--deny drop-without-if-exists --no-lint` hides it too (last one wins, M7-10)

## Out of scope

- per-rule switches and unknown rule names (M7-10)
- language server settings (M14-02 reuses the same settings value)
- inline suppression comments (later, if wanted)

## Docs

- README.md using it
- roadmap.md editor and lint
