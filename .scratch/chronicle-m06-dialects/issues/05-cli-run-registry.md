# M6-05 chronicle_cli::run(registry) for user dialects

Type: task
Status: open
Blocked by: chronicle-m06-dialects/01, chronicle-m05-simplify/05

## Goal

Users must be able to use their own dialect without a Chronicle release (option B in design.md).

## Slice

A three-line `main` calling `chronicle_cli::run(Registry::builtin().with(acme::dialect()))` gives a binary that accepts `--dialect acme`.

## Touches

- `chronicle-cli` library entry point
- `chronicle-dialects` `Registry`

## Done when

Tests first (conventions.md).

- a test-only crate outside the Chronicle crates registers a dialect and runs `--check` with it

## Out of scope

- `--custom FILE.rs` (chronicle-later)

## Docs

- README.md using it
- roadmap.md M6
