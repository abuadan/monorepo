# M5-01 Verify in the real workspace

Type: task
Status: resolved

## Goal

Every later ticket's "done when" relies on `cargo test` and `cargo clippy -- -D warnings` running from the Cargo workspace root (`rust/`) (conventions.md, working rules). Today tests only ran in a scratch workspace that symlinks the crates, `rust/Cargo.lock` is stale and clippy never ran. Close that first.

## Slice

From the Cargo workspace root (`rust/`): `cargo test` and `cargo clippy -- -D warnings` over the `chronicle` facade crate and every `chronicle-*` crate succeed, and the report says exactly what ran.

## Touches

- `rust/Cargo.toml` workspace members and lints
- `rust/Cargo.lock`
- `BUILD.bazel` files (now verified with `bazel test`)

## Done when

Tests first (conventions.md).

- `rust/Cargo.lock` regenerated for the Chronicle crates
- `cargo test` passes in the real workspace for `chronicle` and every `chronicle-*` crate
- clippy runs once a current toolchain is approved; any warnings fixed or listed as follow-ups
- conventions.md "Current state" section updated to say what is now verified

## Out of scope

- any parser API change (02 onwards)

## Docs

- conventions.md: current state
- roadmap.md: verification state

## Answer

Resolved 12 December 2026. Everything ran in the real repository workspace (`rust/`), with Rust 1.100.1 from `rust-toolchain.toml`, over `chronicle` and all 11 `chronicle-*` crates.

What ran, after the changes below:

- `cargo build --locked --all-targets`: passes with no warnings. `rust/Cargo.lock` was already current (regenerated in `4aff03e`) and is unchanged.
- `cargo test --locked`: 268 tests in 28 test binaries pass, 0 fail.
- `cargo clippy --locked --all-targets -- -D warnings`: clean.
- `cargo check --locked --workspace`: passes (the root `monorepo` package prints 21 unused-dependency warnings of its own; out of scope).
- `bazel test //rust/crates/...`: 18 of 18 targets pass, with clippy (always on in `.bazelrc`) and the Cargo lints. A deliberately reintroduced `0usize` failed the Bazel clippy check, which confirms the lints apply.

Changes:

- `chronicle-dialect/build.rs`: `manual_contains` clippy fix, the only finding before the lints changed.
- All 12 Chronicle `Cargo.toml` files: `[lints] workspace = true`. That surfaced 14 `unseparated_literal_suffix` findings (`0usize` to `0_usize`), all fixed.
- `rust/Cargo.toml`: removed six unused workspace dependencies.
- `rust/.cargo/config.toml`: removed (its only setting was the obsolete `-ld_classic` linker flag).
- `BUILD.bazel`: an `extract_cargo_lints` target per crate and `lint_config` on every library, binary and test. New targets: `//rust/crates/chronicle:invariants_test`, `//rust/crates/chronicle-sqlite:conformance_test`, and doc tests for `chronicle`, `chronicle-dialect` and `chronicle-sqlite`. `rust/BUILD.bazel` exports `Cargo.toml`.
- Docs: conventions.md (working rules, current state), roadmap.md (verification state, M5 step 6), decisions.md (12 December entry).

Follow-up, not done: Bazel's clippy check does not cover `cargo_build_script` targets, so `build.rs` is linted by `cargo clippy` only.
