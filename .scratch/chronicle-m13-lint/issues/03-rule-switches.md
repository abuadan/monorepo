# M13-03 Turning lint rules on and off

Type: task
Status: open
Blocked by: chronicle-m13-lint/01

## Goal

Users choose which rules they see. Every rule's level is switchable, correctness included (decisions.md, 13 December 2026, D8); the levels live in the core settings value from M7-10, which this ticket exposes as flags. Where settings are stored (config file or not) is open: grooming item 4.

## Slice

`chronicle --project models/ --allow drop-without-if-exists` hides that rule; `--deny <rule>` makes it an error (non-zero exit); `--no-lint` hides every lint. Library users pass the same `LintConfig`.

## Touches

- the core settings value (M7-10): stable rule names (`FromStr`, unknown name is an error listing the rules, R4/R5), allow/deny/off for every rule
- `chronicle-cli` flags

## Done when

Tests first (conventions.md).

- test: `--allow` removes only that rule's warnings
- test: `--deny` turns its warnings into errors and the exit code is non-zero
- test: `--no-lint` hides habits rules and leaves correctness rules at their levels
- test: an unknown rule name is an error listing the valid names

## Out of scope

- language server settings (M14-02 reuses the same settings value)
- inline suppression comments (later, if wanted)

## Docs

- README.md using it
- roadmap.md editor and lint
