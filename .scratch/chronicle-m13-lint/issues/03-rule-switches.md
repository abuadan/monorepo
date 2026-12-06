# M13-03 Turning lint rules on and off

Type: task
Status: open
Blocked by: chronicle-m13-lint/01

## Goal

Users choose which lints they see. Lints stay on by default (decisions.md, 5 December); each rule can be turned off. The command line and library API are the configuration (no config file, decided 5 December), so the switches are flags and an API value the language server reuses.

## Slice

`chronicle --project models/ --allow drop-without-if-exists` hides that rule; `--deny <rule>` makes it an error (non-zero exit); `--no-lint` hides every lint. Library users pass the same `LintConfig`.

## Touches

- `chronicle-lint`: stable rule names (`FromStr`, unknown name is an error listing the rules, R4/R5), `LintConfig` with allow/deny/off
- `chronicle-cli` flags

## Done when

Tests first (conventions.md).

- test: `--allow` removes only that rule's warnings
- test: `--deny` turns its warnings into errors and the exit code is non-zero
- test: `--no-lint` leaves syntax and name errors untouched
- test: an unknown rule name is an error listing the valid names

## Out of scope

- language server settings (M14-02 reuses `LintConfig`)
- inline suppression comments (later, if wanted)

## Docs

- README.md using it
- roadmap.md editor and lint
