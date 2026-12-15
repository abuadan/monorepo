# M22-12 Checks mechanism

Type: task
Status: open
Blocked by: chronicle-m22-binding/02, chronicle-m22-binding/09, chronicle-m21-project/01

## Goal

One way to report and switch every rule, correctness included, shared by the CLI, the language server and CI (D8). The mechanism and the correctness rules are core; other families plug in from `chronicle-lint` (M26).

## Slice

The binder's unknown-table finding goes through the mechanism: it has the stable name `unknown-table` and a default level of error; `--allow unknown-table` turns it off while the summary counts it as suppressed and the fact stays in the model. `[rules]` in `chronicle.toml` sets the same levels for the project.

## Touches

- which crate holds the mechanism: a row in design.md's crate map first (D27; roadmap.md Q3)
- a public rule trait: stable name, family, default level (off, warn, error), findings with evidence and fixes where possible
- one settings value holding every rule's level; `--allow` and `--deny` per rule or family, applied in command-line order, last one wins; `[rules]` in `chronicle.toml` for project-wide levels (D53), overridden by the command line
- fix blocking: a rule can declare that its finding blocks fixes of a given kind on the same statement, and the blocked fix says why (D63)
- existing binder errors become correctness rules; M22's other tickets add theirs (`unknown-column`, `defined-twice`, `schema-change-outside-migrations`, ...)
- the `text` output (D59): `rustc`-style, with snippet, caret, fix and colour; the summary counts suppressed findings, and the exit code follows the chosen levels

## Done when

Tests first (conventions.md).

- turning a correctness rule off hides its findings, the summary counts them as suppressed, and the fact is still in the model
- raising a warning to error changes the exit code
- an unknown rule name is an error listing the valid names, with "did you mean"
- `--allow unknown-table --deny unknown-table` makes it an error, and the reverse order turns it off
- `[rules] unknown-table = "warn"` in `chronicle.toml` applies, and `--deny unknown-table` overrides it
- a test rule that blocks `add-if-exists` fixes withholds another test rule's fix on the same statement and says why

## Out of scope

- habits, data-safety and other families (M26); acceptances and the baseline (M24); other output formats (M25)

## Docs

- design.md crate map and checks; README.md (Today)
