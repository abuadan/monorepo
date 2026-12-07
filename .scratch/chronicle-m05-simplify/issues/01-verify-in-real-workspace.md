# M5-01 Verify in the real workspace

Type: task
Status: open

## Goal

Every later ticket's "done when" relies on `cargo test` and `cargo clippy -- -D warnings` running from the Cargo workspace root (`rust/`) (conventions.md, working rules). Today tests only ran in a scratch workspace that symlinks the crates, `rust/Cargo.lock` is stale and clippy never ran. Close that first.

## Slice

From the Cargo workspace root (`rust/`): `cargo test` and `cargo clippy -- -D warnings` over the `chronicle` facade crate and every `chronicle-*` crate succeed, and the report says exactly what ran.

## Touches

- `rust/Cargo.toml` workspace members
- `rust/Cargo.lock`
- hand-edited `BUILD.bazel` files (reported as untested; never run Bazel)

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
