# M20-04 `chronicle_cli::run(registry)` for user dialects

Type: task
Status: open
Blocked by: chronicle-m20-base/01 (01 and 10 are resolved and archived: `chronicle-archive/chronicle-m20-base/issues/01-rename-standard-to-ansi.md`, `chronicle-archive/chronicle-m20-base/issues/10-dialect-layer-split.md`)

## Goal

A user can use their own dialect without a Chronicle release: the custom binary is the first route (D74; design.md, option B).

## Slice

A three-line `main` calling `chronicle_cli::run(Registry::builtin().with(acme::dialect()))` gives a binary that accepts `--dialect acme` and behaves as `chronicle` in everything else.

## Touches

- `chronicle-cli`: the library entry point `run(registry)`; the `chronicle` binary becomes `run(Registry::builtin())`
- `chronicle-dialects`: `Registry::with`, refusing a name that is already registered

## Done when

Tests first (conventions.md).

- a test-only crate outside the Chronicle crates registers a dialect and runs `--check` with it
- registering a second dialect named `ansi` is an error naming the clash

## Out of scope

- `--custom FILE.rs`, built on demand (later)

## Docs

- README.md (Today), design.md (your own dialect without a release)
