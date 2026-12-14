# M7-10 Checks mechanism

Type: task
Status: open
Blocked by: chronicle-m07-names/01

## Goal

One way to report and switch every rule, correctness included, shared by the CLI, the LSP and CI (decisions.md, 13 December 2026, D8, D22). The mechanism and the correctness rules are core; habits and safety rules ship as crates on top that plug into it (M13).

## Slice

The binder's unknown-table error goes through the mechanism: it has a stable rule name and a default level of error, and `--allow unknown-table` turns it off while the summary still counts it as suppressed and the underlying fact stays recorded.

## Touches

- a public rule trait: stable name, family (correctness, safety, habits), default level (off, warn, error), findings with evidence and fixes where possible
- one settings value holding the level of every rule
- `--allow <rule>` and `--deny <rule>` for every rule, correctness and rule crates alike (M13-03 adds only `--no-lint` for the habits family; ownership clarified 14 December 2026); switches apply in command-line order and the last one wins, whether it names a rule or a family, as in rustc and Clippy (decisions.md, 14 December 2026)
- the CLI summary counts suppressed findings; the exit code follows the chosen levels
- existing binder errors become correctness rules

## Done when

Tests first (conventions.md).

- test: turning a correctness rule off hides its findings, the summary counts them as suppressed, and the fact is still in the model
- test: raising a warning to error changes the exit code
- test: an unknown rule name is an error listing the valid names (R4, R5)
- test: `--allow unknown-table --deny unknown-table` makes it an error, and the reverse order turns it off (last one wins)

## Out of scope

- habits rules (M13)
- where settings are stored (grooming item 4: config file); flags and the library API only for now

## Docs

- roadmap.md editor and lint
- design.md layers
