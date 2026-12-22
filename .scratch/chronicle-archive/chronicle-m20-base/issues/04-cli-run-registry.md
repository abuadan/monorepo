# M20-04 `chronicle_cli::run(registry)` for user dialects

Type: task
Status: resolved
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

## Answer

Built (22 December 2026):

- `Registry::with` in `chronicle-dialects` returns `Result<Registry, DuplicateDialect>` and refuses a name already registered, ignoring ASCII case (tests `registering_a_second_dialect_named_ansi_is_an_error_naming_the_clash`, `a_registered_dialect_is_found_by_name_and_listed_last`).
- `chronicle_cli::run` takes `impl Into<Result<Registry, DuplicateDialect>>`, so the three-line `main` passes `with`'s result straight in and the `chronicle` binary passes `Registry::builtin()`. A refusal is `CliError::DuplicateDialect` (test `a_refused_registration_is_the_commands_error`).
- `rust/crates/acme-dialect`: the test-only crate, a dialect `acme` (`ansi` plus `ANVIL name`) and its binary, using only `chronicle` and `chronicle_cli::run` (tests in `tests/check_command.rs`).
- README.md "Today" and design.md "Your own dialect without a release".

Where the test crate lives: `rust/crates/`, because the workspace takes members from `crates/*` and `bindings/*` and `bazel test //rust/crates/...` must run it. It is not named `chronicle-*`, so it is not a Chronicle crate. It is in `default-members`, so `cargo test` from `rust/` runs it.

Snapshots: none changed.

Counts after this ticket: `cargo test --locked` 637 passed, 0 failed, 0 ignored, 47 binaries; fmt, clippy and doc clean; `bazel test //rust/crates/...` 32 of 32 targets pass.

Deviation: `run` takes `impl Into<Result<...>>` rather than a plain `Registry`, through `impl From<Registry> for Result<Registry, DuplicateDialect>`. `with` must be able to refuse (conventions.md R4 rules out a panic), and `main` returns an `ExitCode`, so it cannot use `?`.
